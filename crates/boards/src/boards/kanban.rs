//! `hermes_cli.kanban` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban:_none_profile`
fn none_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if contains(
                world,
                &set(world, vec![text("none"), text("-"), text("null")]).await?,
                &world.call(&value, "lower", Args::default()).await?,
            )
            .await?
            {
                Val::None
            } else {
                value.clone()
            },
        )
    })
}

/// `hermes_cli.kanban:_parse_metadata_flag`
fn parse_metadata_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !world.is_true(&raw).await? {
            return Ok(Val::tuple([Val::None, Val::Int(0)]));
        }
        let mut metadata = Val::None;
        let mut done_1 = block(async {
            metadata = call(world, "json:loads", Args::new([raw.clone()])).await?;
            if !(world
                .is_instance(&metadata, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("must be a JSON object")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::None,
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("kanban: --metadata: ");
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
        Ok(Val::tuple([metadata.clone(), Val::Int(0)]))
    })
}

/// `hermes_cli.kanban:_run_state_kwargs`
fn run_state_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cmd = locals.take("cmd");
        let st = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("state_type"), Val::None]),
        )
        .await?;
        let sn = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("state_name"), Val::None]),
        )
        .await?;
        if !equal(world, &Val::Bool(st.is_none()), &Val::Bool(sn.is_none())).await? {
            return Ok(Val::tuple([
                Val::None,
                call(
                    world,
                    "hermes_cli.kanban:_err",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("kanban ");
                            shown_1 += &shown(world, &cmd, ' ', "").await?;
                            shown_1.push_str(
                                ": pass both --state-type and --state-name, or omit both",
                            );
                            Val::from(shown_1)
                        },
                        Val::Int(2),
                    ]),
                )
                .await?,
            ]));
        }
        Ok(Val::tuple([
            if st.is_none() {
                NewDict::default().done()
            } else {
                {
                    let new_2 = NewDict::default();
                    new_2.put(
                        text("state_type"),
                        call(world, "builtins:str", Args::new([st.clone()])).await?,
                    );
                    new_2.put(
                        text("state_name"),
                        call(world, "builtins:str", Args::new([sn.clone()])).await?,
                    );
                    new_2.done()
                }
            },
            Val::Int(0),
        ]))
    })
}

/// `hermes_cli.kanban:_parse_workspace_flag`
fn parse_workspace_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !world.is_true(&value).await? {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let v = world.call(&value, "strip", Args::default()).await?;
        if contains(
            world,
            &set(world, vec![text("scratch"), text("worktree")]).await?,
            &v,
        )
        .await?
        {
            return Ok(Val::tuple([v.clone(), Val::None]));
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("dir:"), text("dir")]),
                Val::tuple([text("worktree:"), text("worktree")]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let prefix = part_3;
            let kind = part_4;
            if !(world
                .is_true(
                    &world
                        .call(&v, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let path = world
                .call(
                    &item(
                        world,
                        &v,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&path).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "argparse:ArgumentTypeError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("--workspace ");
                            shown_5 += &shown(world, &prefix, ' ', "").await?;
                            shown_5.push_str(" requires a path after the colon");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::tuple([
                kind.clone(),
                call(world, "posixpath:expanduser", Args::new([path.clone()])).await?,
            ]));
        }
        return Err(raised(
            world,
            &call(
                world,
                "argparse:ArgumentTypeError",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("unknown --workspace value ");
                    shown_6 += &shown(world, &value, 'r', "").await?;
                    shown_6.push_str(": use scratch, worktree, worktree:<path>, or dir:<path>");
                    Val::from(shown_6)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban:_parse_branch_flag`
fn parse_branch_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        let branch = world.call(&value, "strip", Args::default()).await?;
        if !world.is_true(&branch).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentTypeError",
                    Args::new([text("--branch requires a non-empty name")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&branch, "startswith", Args::new([text("-")]))
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentTypeError",
                    Args::new([text("--branch must not start with '-'")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &branch).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ch = thing_4;
                if world
                    .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentTypeError",
                    Args::new([text("--branch must not contain whitespace")]),
                )
                .await?,
            )
            .await);
        }
        Ok(branch.clone())
    })
}

/// `hermes_cli.kanban:_check_dispatcher_presence`
fn check_dispatcher_presence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let mut liveness = Val::None;
        let mut done_1 = block(async {
            let resolve_gateway_liveness = world
                .look_up("gateway.status:resolve_gateway_liveness")
                .await?;
            liveness = world
                .call(
                    &resolve_gateway_liveness,
                    "__call__",
                    Args::default()
                        .with("profile_dir", hermes_home.clone())
                        .with("use_cache", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(true), text("")])));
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
            .is_true(&world.get(&liveness, "probe_error").await?)
            .await?
        {
            return Ok(Val::tuple([Val::Bool(true), text("")]));
        }
        let pid = world.get(&liveness, "pid").await?;
        if world.is_true(&pid).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &call(world, "hermes_cli.kanban:_kanban_config", Args::default())
                                    .await?,
                                "get",
                                Args::new([text("dispatch_in_gateway"), Val::Bool(true)]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::tuple([Val::Bool(true), {
                let mut shown_3 = String::new();
                shown_3.push_str("gateway pid=");
                shown_3 += &shown(world, &pid, ' ', "").await?;
                shown_3.push_str(", dispatch enabled");
                Val::from(shown_3)
            }]));
        }
        if world.is_true(&pid).await? {
            return Ok(Val::tuple([
                Val::Bool(false),
                text(
                    "Gateway is running but kanban.dispatch_in_gateway=false in config.yaml — the task will sit in 'ready' until you flip it back on and restart the gateway, OR run the legacy standalone daemon (`hermes kanban daemon --force`).",
                ),
            ]));
        }
        Ok(Val::tuple([
            Val::Bool(false),
            text(
                "No gateway is running — the task will sit in 'ready' until you start it. Run:\n    hermes gateway start\nThe gateway hosts an embedded dispatcher (tick interval 60s by default); your task will be picked up on the next tick after the gateway comes up.",
            ),
        ]))
    })
}

/// `hermes_cli.kanban:kanban_command`
fn kanban_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let action = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("kanban_action"), Val::None]),
        )
        .await?;
        if !world.is_true(&action).await? {
            let parser = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("_kanban_parser"), Val::None]),
            )
            .await?;
            if !parser.is_none() {
                world.call(&parser, "print_help", Args::default()).await?;
            } else {
                call(world, "builtins:print", Args::new([text("usage: hermes kanban <action> [options]\nRun 'hermes kanban --help' for the full list of actions.")]).with("file", world.look_up("sys:stderr").await?)).await?;
            }
            return Ok(Val::Int(0));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_is_delegated_child_cli_mutation",
                    Args::new([args_.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([text(
                    "kanban: delegate_task child contexts cannot mutate Kanban tasks via the CLI",
                )]),
            )
            .await;
        }
        if equal(world, &action, &text("boards")).await? {
            return call(
                world,
                "hermes_cli.kanban:_dispatch_boards",
                Args::new([args_.clone()]),
            )
            .await;
        }
        let board_override = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("board"), Val::None]),
        )
        .await?;
        let mut board_scope = call(world, "contextlib:nullcontext", Args::default()).await?;
        let mut exc = Val::None;
        if world.is_true(&board_override).await? {
            let mut normed = Val::None;
            let mut done_1 = block(async {
                normed = world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "_normalize_board_slug",
                        Args::new([board_override.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "hermes_cli.kanban:_err",
                                Args::new([
                                    {
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("kanban: ");
                                        shown_3 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_3)
                                    },
                                    Val::Int(2),
                                ]),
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
            if !world.is_true(&normed).await? {
                return call(
                    world,
                    "hermes_cli.kanban:_err",
                    Args::new([text("kanban: --board requires a slug"), Val::Int(2)]),
                )
                .await;
            }
            if (!equal(
                world,
                &normed,
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "DEFAULT_BOARD",
                    )
                    .await?,
            )
            .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban:kb").await?,
                                "board_exists",
                                Args::new([normed.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return call(
                    world,
                    "hermes_cli.kanban:_err",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("kanban: board ");
                        shown_4 += &shown(world, &normed, 'r', "").await?;
                        shown_4.push_str(
                            " does not exist. Create it with `hermes kanban boards create ",
                        );
                        shown_4 += &shown(world, &normed, ' ', "").await?;
                        shown_4.push_str("`.");
                        Val::from(shown_4)
                    }]),
                )
                .await;
            }
            board_scope = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "scoped_current_board",
                    Args::new([normed.clone()]),
                )
                .await?;
        }
        let scope_5 = board_scope.clone();
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            if equal(world, &action, &text("repair")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_cmd_repair",
                        Args::new([args_.clone()]),
                    )
                    .await?,
                ));
            }
            let mut done_7 = block(async {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "init_db",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "hermes_cli.kanban:_err",
                                Args::new([{
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("kanban: could not initialize database: ");
                                    shown_9 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_9)
                                }]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let handler = world
                .call(
                    &world.look_up("hermes_cli.kanban:_HANDLERS").await?,
                    "get",
                    Args::new([action.clone()]),
                )
                .await?;
            if !world.is_true(&handler).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("kanban: unknown action ");
                                shown_10 += &shown(world, &action, 'r', "").await?;
                                Val::from(shown_10)
                            },
                            Val::Int(2),
                        ]),
                    )
                    .await?,
                ));
            }
            let mut done_11 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_12 = world
                                .call(&handler, "__call__", Args::new([args_.clone()]))
                                .await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_13) = &done_11 {
                let error_13 = error_13.clone();
                if takes(
                    world,
                    &error_13,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:RuntimeError")?,
                        world.name("builtins:PermissionError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_13.clone());
                    done_11 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "hermes_cli.kanban:_err",
                                Args::new([{
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("kanban: ");
                                    shown_14 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_14)
                                }]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_profile_author`
fn profile_author(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_profile_name = world
            .look_up("hermes_cli.profiles:current_profile_name")
            .await?;
        Ok({
            let first_1 = world
                .call(&current_profile_name, "__call__", Args::new([text("user")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("user")
            }
        })
    })
}

/// `hermes_cli.kanban:_is_delegated_child_cli_mutation`
fn is_delegated_child_cli_mutation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let action = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("kanban_action"), Val::None]),
        )
        .await?;
        if equal(world, &action, &text("boards")).await? {
            if !contains(
                world,
                &world
                    .look_up("hermes_cli.kanban:_DELEGATED_CHILD_DENIED_BOARD_ACTIONS")
                    .await?,
                &{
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
                },
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
        } else if !contains(
            world,
            &world
                .look_up("hermes_cli.kanban:_DELEGATED_CHILD_DENIED_ACTIONS")
                .await?,
            &action,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let kanban_path_is_fenced = world
            .look_up("agent.delegation_context:kanban_path_is_fenced")
            .await?;
        Ok({
            let first_2 = world
                .call(
                    &kanban_path_is_fenced,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.look_up("hermes_cli.kanban:kb").await?,
                            "kanban_home",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(
                        &kanban_path_is_fenced,
                        "__call__",
                        Args::new([world
                            .call(
                                &world.look_up("hermes_cli.kanban:kb").await?,
                                "kanban_db_path",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.kanban:_joined_words`
fn joined_words(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let words = locals.take("words");
        Ok(if world.is_true(&words).await? {
            world
                .call(
                    &world
                        .call(&text(" "), "join", Args::new([words.clone()]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban:_stripped_or_none`
fn stripped_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(if value.is_none() {
            Val::None
        } else {
            {
                let first_1 = world.call(&value, "strip", Args::default()).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `hermes_cli.kanban:_ok_or_err`
fn ok_or_err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ok_ = locals.take("ok");
        let fail = locals.take("fail");
        let done = locals.take("done");
        if !world.is_true(&ok_).await? {
            return call(world, "hermes_cli.kanban:_err", Args::new([fail.clone()])).await;
        }
        call(world, "builtins:print", Args::new([done.clone()])).await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_bulk_ids`
fn bulk_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        op(
            world,
            Op::Add,
            &list(vec![world.get(&args_, "task_id").await?]),
            &call(
                world,
                "builtins:list",
                Args::new([{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("ids"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        list(vec![])
                    }
                }]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.kanban:_require_ids`
fn require_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let ids = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = world.get(&args_, "task_ids").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if !world.is_true(&ids).await? {
            return Ok(Val::tuple([
                ids.clone(),
                call(
                    world,
                    "hermes_cli.kanban:_err",
                    Args::new([text("at least one task_id is required")]),
                )
                .await?,
            ]));
        }
        Ok(Val::tuple([ids.clone(), Val::Int(0)]))
    })
}

/// `hermes_cli.kanban:_parse_duration`
fn parse_duration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let val = locals.take("val");
        if val.is_none() || (equal(world, &val, &text("")).await?) {
            return Ok(Val::None);
        }
        let s = world
            .call(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([val.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([s.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let units = {
            let new_3 = NewDict::default();
            new_3.put(text("s"), Val::Int(1));
            new_3.put(text("m"), Val::Int(60));
            new_3.put(text("h"), Val::Int(3600));
            new_3.put(text("d"), Val::Int(86_400));
            new_3.done()
        };
        if !(world.is_true(&s).await?
            && (contains(world, &units, &item(world, &s, &Val::Int(-1)).await?).await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("malformed duration ");
                        shown_4 += &shown(world, &val, 'r', "").await?;
                        shown_4.push_str(" (expected 30s, 5m, 2h, 1d, or a number)");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut n = Val::None;
        let mut done_5 = block(async {
            n = call(
                world,
                "builtins:float",
                Args::new([item(
                    world,
                    &s,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("malformed duration ");
                                shown_7 += &shown(world, &val, 'r', "").await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:int",
            Args::new([op(
                world,
                Op::Mul,
                &n,
                &item(world, &units, &item(world, &s, &Val::Int(-1)).await?).await?,
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_init`
fn cmd_init(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "init_db",
                Args::default(),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Kanban DB initialized at ");
                shown_1 += &shown(world, &path, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let mut profiles = Val::None;
        let mut done_2 = block(async {
            profiles = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_profiles_on_disk",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    profiles = list(vec![]);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&profiles).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Discovered ");
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([profiles.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" profile(s) on disk; any of these can be an --assignee:");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            let mut each_5 = Each::of(world, &profiles).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let name = thing_6;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("  ");
                        shown_7 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            }
        } else {
            call(world, "builtins:print", Args::new([text("No profiles found under ~/.hermes/profiles/.\nCreate one with `hermes -p <name> setup` before assigning tasks.")])).await?;
        }
        call(world, "builtins:print", Args::new([text("\nNext step: start the gateway so ready tasks actually get picked up.\n  hermes gateway start\n\nThe gateway hosts an embedded dispatcher that ticks every 60 seconds\nby default (config: kanban.dispatch_interval_seconds). Without a\nrunning gateway, tasks stay in 'ready' forever.")])).await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_heartbeat`
fn cmd_heartbeat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbd").await?,
                    "heartbeat_worker",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?])
                        .with(
                            "note",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("note"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "expected_run_id",
                            call(
                                world,
                                "hermes_cli.kanban:_worker_run_id_for",
                                Args::new([world.get(&args_, "task_id").await?]),
                            )
                            .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("cannot heartbeat ");
                    shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_4.push_str(" (not running?)");
                    Val::from(shown_4)
                },
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("Heartbeat recorded for ");
                    shown_5 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_5)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_assignees`
fn cmd_assignees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut data = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            data = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "known_assignees",
                    Args::new([conn.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([args_.clone(), data.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        if !world.is_true(&data).await? {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "(no assignees — create a profile with `hermes -p <name> setup`)",
                )]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &text("NAME"), ' ', "20s").await?;
                shown_4.push_str("  ");
                shown_4 += &shown(world, &text("ON DISK"), ' ', "8s").await?;
                shown_4.push_str("  COUNTS");
                Val::from(shown_4)
            }]),
        )
        .await?;
        let mut each_5 = Each::of(world, &data).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            let on_disk = if world
                .is_true(&item(world, &entry, &text("on_disk")).await?)
                .await?
            {
                text("yes")
            } else {
                text("no")
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7 += &shown(
                        world,
                        &item(world, &entry, &text("name")).await?,
                        ' ',
                        "20s",
                    )
                    .await?;
                    shown_7.push_str("  ");
                    shown_7 += &shown(world, &on_disk, ' ', "8s").await?;
                    shown_7.push_str("  ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban:_fmt_counts",
                            Args::new([
                                {
                                    let first_8 = item(world, &entry, &text("counts")).await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                text("(idle)"),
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
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_create`
fn cmd_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let is_dispatcher_owned_worker_context = world
            .look_up("agent.delegation_context:is_dispatcher_owned_worker_context")
            .await?;
        let mut body = world.get(&args_, "body").await?;
        let body_file = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("body_file"), Val::None]),
        )
        .await?;
        if !body.is_none() && !body_file.is_none() {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban: --body and --body-file are mutually exclusive"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut exc = Val::None;
        if !body_file.is_none() {
            let mut done_1 = block(async {
                body = if equal(world, &body_file, &text("-")).await? {
                    call(world, "sys:stdin.read", Args::default()).await?
                } else {
                    world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban:Path",
                                Args::new([body_file.clone()]),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "hermes_cli.kanban:_err",
                                Args::new([
                                    {
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("kanban: --body-file: ");
                                        shown_3 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_3)
                                    },
                                    Val::Int(2),
                                ]),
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
        }
        let mut ws_kind = Val::None;
        let mut ws_path = Val::None;
        let mut branch_name = Val::None;
        let mut done_4 = block(async {
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban:_parse_workspace_flag",
                    Args::new([world.get(&args_, "workspace").await?]),
                )
                .await?,
            )
            .await?;
            ws_kind = part_5;
            ws_path = part_6;
            branch_name = call(
                world,
                "hermes_cli.kanban:_parse_branch_flag",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("branch"), Val::None]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_4 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &world.look_up("argparse:ArgumentTypeError").await?,
            )
            .await?
            {
                exc = Val::from(error_7.clone());
                done_4 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([
                                {
                                    let mut shown_8 = String::new();
                                    shown_8.push_str("kanban: ");
                                    shown_8 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_8)
                                },
                                Val::Int(2),
                            ]),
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
        if world.is_true(&branch_name).await?
            && (!equal(world, &ws_kind, &text("worktree")).await?)
        {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban: --branch is only valid with --workspace worktree"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut max_runtime = Val::None;
        let mut done_9 = block(async {
            max_runtime = call(
                world,
                "hermes_cli.kanban:_parse_duration",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("max_runtime"), Val::None]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                exc = Val::from(error_10.clone());
                done_9 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([
                                {
                                    let mut shown_11 = String::new();
                                    shown_11.push_str("kanban: --max-runtime: ");
                                    shown_11 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_11)
                                },
                                Val::Int(2),
                            ]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let max_retries = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("max_retries"), Val::None]),
        )
        .await?;
        if !max_retries.is_none()
            && (ordered(world, &max_retries, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
        {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    {
                        let mut shown_12 = String::new();
                        shown_12.push_str("kanban: --max-retries must be >= 1 (got ");
                        shown_12 += &shown(world, &max_retries, ' ', "").await?;
                        shown_12.push_str("); use 1 to trip on the first failure.");
                        Val::from(shown_12)
                    },
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut task_id = Val::None;
        let mut task = Val::None;
        let scope_13 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_15 = enter(world, &scope_13).await?;
        let done_14 = block(async {
            let conn = entered_15;
            task_id = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "create_task",
                    Args::new([conn.clone()])
                        .with("title", world.get(&args_, "title").await?)
                        .with("body", body.clone())
                        .with("assignee", world.get(&args_, "assignee").await?)
                        .with("created_by", {
                            let first_16 = world.get(&args_, "created_by").await?;
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                call(world, "hermes_cli.kanban:_profile_author", Args::default())
                                    .await?
                            }
                        })
                        .with("workspace_kind", ws_kind.clone())
                        .with("workspace_path", ws_path.clone())
                        .with("branch_name", branch_name.clone())
                        .with(
                            "project_id",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("project"), Val::None]),
                            )
                            .await?,
                        )
                        .with("tenant", world.get(&args_, "tenant").await?)
                        .with("priority", world.get(&args_, "priority").await?)
                        .with(
                            "parents",
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([{
                                    let first_17 = world.get(&args_, "parent").await?;
                                    if world.is_true(&first_17).await? {
                                        first_17
                                    } else {
                                        Val::tuple([])
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .with(
                            "triage",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.clone(), text("triage"), Val::Bool(false)]),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .with(
                            "idempotency_key",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("idempotency_key"), Val::None]),
                            )
                            .await?,
                        )
                        .with("max_runtime_seconds", max_runtime.clone())
                        .with("skills", {
                            let first_18 = call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("skills"), Val::None]),
                            )
                            .await?;
                            if world.is_true(&first_18).await? {
                                first_18
                            } else {
                                Val::None
                            }
                        })
                        .with("max_retries", max_retries.clone())
                        .with(
                            "model_override",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("model_override"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "provider_override",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("provider_override"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "goal_mode",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.clone(), text("goal_mode"), Val::Bool(false)]),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .with(
                            "goal_max_turns",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("goal_max_turns"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "completion_contract",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("completion_contract"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "initial_status",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("initial_status"), text("running")]),
                            )
                            .await?,
                        )
                        .with(
                            "creator_task_id",
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &is_dispatcher_owned_worker_context,
                                            "__call__",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                call(
                                    world,
                                    "os:environ.get",
                                    Args::new([text("HERMES_KANBAN_TASK")]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        ),
                )
                .await?;
            task = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), task_id.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_13, done_14).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban:_print_json",
                Args::new([call(
                    world,
                    "hermes_cli.kanban:_task_to_dict",
                    Args::new([task.clone()]),
                )
                .await?]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_19 = String::new();
                    shown_19.push_str("Created ");
                    shown_19 += &shown(world, &task_id, ' ', "").await?;
                    shown_19.push_str("  (");
                    shown_19 += &shown(world, &world.get(&task, "status").await?, ' ', "").await?;
                    shown_19.push_str(", assignee=");
                    shown_19 += &shown(
                        world,
                        &{
                            let first_20 = world.get(&task, "assignee").await?;
                            if world.is_true(&first_20).await? {
                                first_20
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_19.push_str(")");
                    Val::from(shown_19)
                }]),
            )
            .await?;
            if (equal(world, &world.get(&task, "status").await?, &text("ready")).await?)
                && world.is_true(&world.get(&task, "assignee").await?).await?
            {
                let [part_21, part_22] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban:_check_dispatcher_presence",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                let running = part_21;
                let message = part_22;
                if !world.is_true(&running).await? && world.is_true(&message).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_23 = String::new();
                            shown_23.push_str("\n⚠  ");
                            shown_23 += &shown(world, &message, ' ', "").await?;
                            Val::from(shown_23)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_swarm`
fn cmd_swarm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut workers = Val::None;
        let mut done_1 = block(async {
            workers = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &{
                    let first_5 = world.get(&args_, "worker").await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        list(vec![])
                    }
                })
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let raw = thing_4;
                    all_2.push(
                        world
                            .call(
                                &world.look_up("hermes_cli.kanban:ks").await?,
                                "parse_worker_arg",
                                Args::new([raw.clone()]),
                            )
                            .await?,
                    );
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("kanban swarm: ");
                                    shown_7 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_7)
                                },
                                Val::Int(2),
                            ]),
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
        if !world.is_true(&workers).await? {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban swarm: at least one --worker is required"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut created = Val::None;
        let scope_8 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_10 = enter(world, &scope_8).await?;
        let done_9 = block(async {
            let conn = entered_10;
            created = world
                .call(
                    &world.look_up("hermes_cli.kanban:ks").await?,
                    "create_swarm",
                    Args::new([conn.clone()])
                        .with("goal", world.get(&args_, "goal").await?)
                        .with("workers", workers.clone())
                        .with("verifier_assignee", world.get(&args_, "verifier").await?)
                        .with(
                            "synthesizer_assignee",
                            world.get(&args_, "synthesizer").await?,
                        )
                        .with("tenant", world.get(&args_, "tenant").await?)
                        .with("created_by", {
                            let first_11 = world.get(&args_, "created_by").await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                call(world, "hermes_cli.kanban:_profile_author", Args::default())
                                    .await?
                            }
                        })
                        .with("priority", world.get(&args_, "priority").await?)
                        .with(
                            "idempotency_key",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("idempotency_key"), Val::None]),
                            )
                            .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban:_print_json",
                Args::new([world.call(&created, "as_dict", Args::default()).await?]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_12 = String::new();
                            shown_12.push_str("Swarm root: ");
                            shown_12 +=
                                &shown(world, &world.get(&created, "root_id").await?, ' ', "")
                                    .await?;
                            shown_12.push_str("\nWorkers: ");
                            Val::from(shown_12)
                        },
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&created, "worker_ids").await?]),
                            )
                            .await?,
                    )
                    .await?,
                    &{
                        let mut shown_13 = String::new();
                        shown_13.push_str("\nVerifier: ");
                        shown_13 +=
                            &shown(world, &world.get(&created, "verifier_id").await?, ' ', "")
                                .await?;
                        shown_13.push_str("\nSynthesizer: ");
                        shown_13 += &shown(
                            world,
                            &world.get(&created, "synthesizer_id").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_13)
                    },
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_list`
fn cmd_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut assignee = world.get(&args_, "assignee").await?;
        if world.is_true(&world.get(&args_, "mine").await?).await?
            && !world.is_true(&assignee).await?
        {
            assignee = call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?;
        }
        let mut tasks = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "recompute_ready",
                    Args::new([conn.clone()]),
                )
                .await?;
            tasks = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_tasks",
                    Args::new([conn.clone()])
                        .with("assignee", assignee.clone())
                        .with("status", world.get(&args_, "status").await?)
                        .with("tenant", world.get(&args_, "tenant").await?)
                        .with("session_id", world.get(&args_, "session").await?)
                        .with("include_archived", world.get(&args_, "archived").await?)
                        .with(
                            "order_by",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("sort"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "workflow_template_id",
                            world.get(&args_, "workflow_template_id").await?,
                        )
                        .with(
                            "current_step_key",
                            world.get(&args_, "current_step_key").await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([
                        args_.clone(),
                        list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(world, &tasks).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let t_2 = thing_6;
                                all_4.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_task_to_dict",
                                        Args::new([t_2.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_4
                        }),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        let mut all_boards = Val::None;
        let mut done_7 = block(async {
            all_boards = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_boards",
                    Args::default().with("include_archived", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    all_boards = list(vec![]);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([all_boards.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let other_count = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([all_boards.clone()])).await?,
                &Val::Int(1),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("Board: ");
                    shown_9 += &shown(
                        world,
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban:kb").await?,
                                "get_current_board",
                                Args::default(),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str(" (");
                    shown_9 += &shown(world, &other_count, ' ', "").await?;
                    shown_9.push_str(" other board");
                    shown_9 += &shown(
                        world,
                        &if !equal(world, &other_count, &Val::Int(1)).await? {
                            text("s")
                        } else {
                            text("")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str(" — `hermes kanban boards list`)\n");
                    Val::from(shown_9)
                }]),
            )
            .await?;
        }
        if !world.is_true(&tasks).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("(no matching tasks)")]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let mut each_10 = Each::of(world, &tasks).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let t = thing_11;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.kanban:_fmt_task_line",
                    Args::new([t.clone()]),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_print_diagnostics`
fn print_diagnostics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diags = locals.take("diags");
        let indent = locals.take("indent");
        let with_kind = locals.take("with_kind");
        let sev_marker = {
            let new_1 = NewDict::default();
            new_1.put(text("warning"), text("⚠"));
            new_1.put(text("error"), text("!!"));
            new_1.put(text("critical"), text("!!!"));
            new_1.done()
        };
        let mut bits = Val::None;
        let mut a = Val::None;
        let mut each_2 = Each::of(world, &diags).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let d = thing_3;
            let head = if world.is_true(&with_kind).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &world.get(&d, "kind").await?, ' ', "").await?;
                    shown_4.push_str(": ");
                    shown_4 += &shown(world, &world.get(&d, "title").await?, ' ', "").await?;
                    Val::from(shown_4)
                }
            } else {
                world.get(&d, "title").await?
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &indent, ' ', "").await?;
                    shown_5 += &shown(
                        world,
                        &world
                            .call(
                                &sev_marker,
                                "get",
                                Args::new([world.get(&d, "severity").await?, text("?")]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str(" [");
                    shown_5 += &shown(world, &world.get(&d, "severity").await?, ' ', "").await?;
                    shown_5.push_str("] ");
                    shown_5 += &shown(world, &head, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
            if world.is_true(&world.get(&d, "data").await?).await? {
                bits = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(&world.get(&d, "data").await?, "items", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let k = part_9;
                        let v = part_10;
                        all_6.push(
                            if world.is_instance(&v, &world.name("builtins:list")?).await? {
                                {
                                    let mut shown_11 = String::new();
                                    shown_11 += &shown(world, &k, ' ', "").await?;
                                    shown_11.push_str("=");
                                    shown_11 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &text(","),
                                                "join",
                                                Args::new([list({
                                                    let mut all_12 = Vec::new();
                                                    let mut each_13 = Each::of(world, &v).await?;
                                                    while let Some(thing_14) =
                                                        each_13.next(world).await?
                                                    {
                                                        let x = thing_14;
                                                        all_12.push(
                                                            call(
                                                                world,
                                                                "builtins:str",
                                                                Args::new([x.clone()]),
                                                            )
                                                            .await?,
                                                        );
                                                    }
                                                    all_12
                                                })]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_11)
                                }
                            } else {
                                {
                                    let mut shown_15 = String::new();
                                    shown_15 += &shown(world, &k, ' ', "").await?;
                                    shown_15.push_str("=");
                                    shown_15 += &shown(world, &v, ' ', "").await?;
                                    Val::from(shown_15)
                                }
                            },
                        );
                    }
                    all_6
                });
                if world.is_true(&bits).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_16 = String::new();
                            shown_16 += &shown(world, &indent, ' ', "").await?;
                            shown_16.push_str("   data: ");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&text(" | "), "join", Args::new([bits.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_16)
                        }]),
                    )
                    .await?;
                }
            }
            let mut each_17 = Each::of(world, &world.get(&d, "actions").await?).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                a = thing_18;
                if world.is_true(&world.get(&a, "suggested").await?).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19 += &shown(world, &indent, ' ', "").await?;
                            shown_19.push_str("   → ");
                            shown_19 +=
                                &shown(world, &world.get(&a, "label").await?, ' ', "").await?;
                            Val::from(shown_19)
                        }]),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_print_section`
fn print_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        let lines = locals.take("lines");
        call(world, "builtins:print", Args::default()).await?;
        call(world, "builtins:print", Args::new([title.clone()])).await?;
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_show`
fn cmd_show(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_run_state_kwargs",
                Args::new([args_.clone(), text("show")]),
            )
            .await?,
        )
        .await?;
        let rsk = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let mut graph = Val::None;
        let want_json = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("json"), Val::Bool(false)]),
        )
        .await?;
        let mut task = Val::None;
        let mut comments = Val::None;
        let mut events = Val::None;
        let mut parents = Val::None;
        let mut children = Val::None;
        let mut runs = Val::None;
        let mut latest_summary = Val::None;
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = entered_5;
            task = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            if !world.is_true(&task).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("no such task: ");
                            shown_6 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "")
                                .await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                ));
            }
            comments = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_comments",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            events = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_events",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            parents = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "parent_ids",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            children = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "child_ids",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            runs = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_runs",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?])
                        .all_named(&rsk, world)
                        .await?,
                )
                .await?;
            latest_summary = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "latest_summary",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            if !world.is_true(&want_json).await? {
                graph = world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "task_graph_context",
                        Args::new([conn.clone(), world.get(&task, "id").await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&want_json).await? {
            call(
                world,
                "hermes_cli.kanban:_print_json",
                Args::new([{
                    let new_7 = NewDict::default();
                    new_7.put(
                        text("task"),
                        call(
                            world,
                            "hermes_cli.kanban:_task_to_dict",
                            Args::new([task.clone()]),
                        )
                        .await?,
                    );
                    new_7.put(text("latest_summary"), latest_summary.clone());
                    new_7.put(text("parents"), parents.clone());
                    new_7.put(text("children"), children.clone());
                    new_7.put(
                        text("comments"),
                        list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &comments).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let c = thing_10;
                                all_8.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_obj_dict",
                                        Args::new([
                                            c.clone(),
                                            Val::tuple([
                                                text("author"),
                                                text("body"),
                                                text("created_at"),
                                            ]),
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_8
                        }),
                    );
                    new_7.put(
                        text("events"),
                        list({
                            let mut all_11 = Vec::new();
                            let mut each_12 = Each::of(world, &events).await?;
                            while let Some(thing_13) = each_12.next(world).await? {
                                let e = thing_13;
                                all_11.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_obj_dict",
                                        Args::new([
                                            e.clone(),
                                            Val::tuple([
                                                text("kind"),
                                                text("payload"),
                                                text("created_at"),
                                                text("run_id"),
                                            ]),
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_11
                        }),
                    );
                    new_7.put(
                        text("runs"),
                        list({
                            let mut all_14 = Vec::new();
                            let mut each_15 = Each::of(world, &runs).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let r_2 = thing_16;
                                all_14.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_obj_dict",
                                        Args::new([
                                            r_2.clone(),
                                            world
                                                .look_up("hermes_cli.kanban:_SHOW_RUN_FIELDS")
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_14
                        }),
                    );
                    new_7.done()
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let field = world.closure(
            "hermes_cli.kanban:_cmd_show.<locals>.field",
            &[],
            cmd_show_field,
            vec![
                Param {
                    name: "label",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_17 = String::new();
                shown_17.push_str("Task ");
                shown_17 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                shown_17.push_str(": ");
                shown_17 += &shown(world, &world.get(&task, "title").await?, ' ', "").await?;
                Val::from(shown_17)
            }]),
        )
        .await?;
        world
            .call(
                &field,
                "__call__",
                Args::new([text("status"), world.get(&task, "status").await?]),
            )
            .await?;
        world
            .call(
                &field,
                "__call__",
                Args::new([text("assignee"), {
                    let first_18 = world.get(&task, "assignee").await?;
                    if world.is_true(&first_18).await? {
                        first_18
                    } else {
                        text("-")
                    }
                }]),
            )
            .await?;
        if world.is_true(&world.get(&task, "tenant").await?).await? {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([text("tenant"), world.get(&task, "tenant").await?]),
                )
                .await?;
        }
        world
            .call(
                &field,
                "__call__",
                Args::new([
                    text("workspace"),
                    op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_19 = String::new();
                            shown_19 +=
                                &shown(world, &world.get(&task, "workspace_kind").await?, ' ', "")
                                    .await?;
                            Val::from(shown_19)
                        },
                        &if world
                            .is_true(&world.get(&task, "workspace_path").await?)
                            .await?
                        {
                            {
                                let mut shown_20 = String::new();
                                shown_20.push_str(" @ ");
                                shown_20 += &shown(
                                    world,
                                    &world.get(&task, "workspace_path").await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_20)
                            }
                        } else {
                            text("")
                        },
                    )
                    .await?,
                ]),
            )
            .await?;
        if world
            .is_true(&world.get(&task, "branch_name").await?)
            .await?
        {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([text("branch"), world.get(&task, "branch_name").await?]),
                )
                .await?;
        }
        if world.is_true(&world.get(&task, "skills").await?).await? {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([
                        text("skills"),
                        world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&task, "skills").await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&task, "model_override").await?)
            .await?
        {
            let prov = if world
                .is_true(&world.get(&task, "provider_override").await?)
                .await?
            {
                {
                    let mut shown_21 = String::new();
                    shown_21.push_str(" (provider: ");
                    shown_21 += &shown(
                        world,
                        &world.get(&task, "provider_override").await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_21.push_str(")");
                    Val::from(shown_21)
                }
            } else {
                text("")
            };
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([text("model"), {
                        let mut shown_22 = String::new();
                        shown_22 +=
                            &shown(world, &world.get(&task, "model_override").await?, ' ', "")
                                .await?;
                        shown_22 += &shown(world, &prov, ' ', "").await?;
                        Val::from(shown_22)
                    }]),
                )
                .await?;
        }
        if !world.get(&task, "max_retries").await?.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("  max-retries: ");
                    shown_23 +=
                        &shown(world, &world.get(&task, "max_retries").await?, ' ', "").await?;
                    shown_23.push_str(" (task)");
                    Val::from(shown_23)
                }]),
            )
            .await?;
        } else {
            let cfg_val = world
                .call(
                    &call(world, "hermes_cli.kanban:_kanban_config", Args::default()).await?,
                    "get",
                    Args::new([text("failure_limit")]),
                )
                .await?;
            if !cfg_val.is_none()
                && (!equal(
                    world,
                    &call(world, "builtins:int", Args::new([cfg_val.clone()])).await?,
                    &world
                        .get(
                            &world.look_up("hermes_cli.kanban:kb").await?,
                            "DEFAULT_FAILURE_LIMIT",
                        )
                        .await?,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_24 = String::new();
                        shown_24.push_str("  max-retries: ");
                        shown_24 += &shown(
                            world,
                            &call(world, "builtins:int", Args::new([cfg_val.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_24.push_str(" (config kanban.failure_limit)");
                        Val::from(shown_24)
                    }]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_25 = String::new();
                        shown_25.push_str("  max-retries: ");
                        shown_25 += &shown(
                            world,
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban:kb").await?,
                                    "DEFAULT_FAILURE_LIMIT",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_25.push_str(" (default)");
                        Val::from(shown_25)
                    }]),
                )
                .await?;
            }
        }
        world
            .call(
                &field,
                "__call__",
                Args::new([text("created"), {
                    let mut shown_26 = String::new();
                    shown_26 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban:_fmt_ts",
                            Args::new([world.get(&task, "created_at").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_26.push_str(" by ");
                    shown_26 += &shown(
                        world,
                        &{
                            let first_27 = world.get(&task, "created_by").await?;
                            if world.is_true(&first_27).await? {
                                first_27
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_26)
                }]),
            )
            .await?;
        let kd = world.look_up("hermes_cli.kanban_diagnostics").await?;
        let diags = world
            .call(
                &kd,
                "compute_task_diagnostics",
                Args::new([task.clone(), events.clone(), runs.clone()])
                    .with("graph", graph.clone()),
            )
            .await?;
        if world.is_true(&diags).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_28 = String::new();
                    shown_28.push_str("\n  Diagnostics (");
                    shown_28 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([diags.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_28.push_str("):");
                    Val::from(shown_28)
                }]),
            )
            .await?;
            call(
                world,
                "hermes_cli.kanban:_print_diagnostics",
                Args::new([diags.clone(), text("    ")]).with("with_kind", Val::Bool(false)),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&task, "started_at").await?)
            .await?
        {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([
                        text("started"),
                        call(
                            world,
                            "hermes_cli.kanban:_fmt_ts",
                            Args::new([world.get(&task, "started_at").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&task, "completed_at").await?)
            .await?
        {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([
                        text("completed"),
                        call(
                            world,
                            "hermes_cli.kanban:_fmt_ts",
                            Args::new([world.get(&task, "completed_at").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        if world.is_true(&parents).await? {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([
                        text("parents"),
                        world
                            .call(&text(", "), "join", Args::new([parents.clone()]))
                            .await?,
                    ]),
                )
                .await?;
        }
        if world.is_true(&children).await? {
            world
                .call(
                    &field,
                    "__call__",
                    Args::new([
                        text("children"),
                        world
                            .call(&text(", "), "join", Args::new([children.clone()]))
                            .await?,
                    ]),
                )
                .await?;
        }
        if world.is_true(&world.get(&task, "body").await?).await? {
            call(
                world,
                "hermes_cli.kanban:_print_section",
                Args::new([text("Body:"), list(vec![world.get(&task, "body").await?])]),
            )
            .await?;
        }
        if world.is_true(&world.get(&task, "result").await?).await? {
            call(
                world,
                "hermes_cli.kanban:_print_section",
                Args::new([
                    text("Result:"),
                    list(vec![world.get(&task, "result").await?]),
                ]),
            )
            .await?;
        } else if world.is_true(&latest_summary).await? {
            call(
                world,
                "hermes_cli.kanban:_print_section",
                Args::new([text("Latest summary:"), list(vec![latest_summary.clone()])]),
            )
            .await?;
        }
        if world.is_true(&comments).await? {
            call(
                world,
                "hermes_cli.kanban:_print_section",
                Args::new([
                    {
                        let mut shown_29 = String::new();
                        shown_29.push_str("Comments (");
                        shown_29 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([comments.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_29.push_str("):");
                        Val::from(shown_29)
                    },
                    list({
                        let mut all_30 = Vec::new();
                        let mut each_31 = Each::of(world, &comments).await?;
                        while let Some(thing_32) = each_31.next(world).await? {
                            let c = thing_32;
                            all_30.push({
                                let mut shown_33 = String::new();
                                shown_33.push_str("  [");
                                shown_33 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.kanban:_fmt_ts",
                                        Args::new([world.get(&c, "created_at").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_33.push_str("] ");
                                shown_33 +=
                                    &shown(world, &world.get(&c, "author").await?, ' ', "").await?;
                                shown_33.push_str(": ");
                                shown_33 +=
                                    &shown(world, &world.get(&c, "body").await?, ' ', "").await?;
                                Val::from(shown_33)
                            });
                        }
                        all_30
                    }),
                ]),
            )
            .await?;
        }
        if world.is_true(&events).await? {
            call(
                world,
                "hermes_cli.kanban:_print_section",
                Args::new([
                    {
                        let mut shown_34 = String::new();
                        shown_34.push_str("Events (");
                        shown_34 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([events.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_34.push_str("):");
                        Val::from(shown_34)
                    },
                    list({
                        let mut all_35 = Vec::new();
                        let mut each_36 = Each::of(
                            world,
                            &item(
                                world,
                                &events,
                                &slice(world, Val::Int(-20), Val::None, Val::None).await?,
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_37) = each_36.next(world).await? {
                            let e = thing_37;
                            all_35.push({
                                let mut shown_38 = String::new();
                                shown_38.push_str("  [");
                                shown_38 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.kanban:_fmt_ts",
                                        Args::new([world.get(&e, "created_at").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_38.push_str("]");
                                shown_38 += &shown(
                                    world,
                                    &if world.is_true(&world.get(&e, "run_id").await?).await? {
                                        {
                                            let mut shown_39 = String::new();
                                            shown_39.push_str(" [run ");
                                            shown_39 += &shown(
                                                world,
                                                &world.get(&e, "run_id").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_39.push_str("]");
                                            Val::from(shown_39)
                                        }
                                    } else {
                                        text("")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_38.push_str(" ");
                                shown_38 +=
                                    &shown(world, &world.get(&e, "kind").await?, ' ', "").await?;
                                shown_38 += &shown(
                                    world,
                                    &if world.is_true(&world.get(&e, "payload").await?).await? {
                                        {
                                            let mut shown_40 = String::new();
                                            shown_40.push_str(" ");
                                            shown_40 += &shown(
                                                world,
                                                &world.get(&e, "payload").await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_40)
                                        }
                                    } else {
                                        text("")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_38)
                            });
                        }
                        all_35
                    }),
                ]),
            )
            .await?;
        }
        if world.is_true(&runs).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_41 = String::new();
                    shown_41.push_str("Runs (");
                    shown_41 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([runs.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_41.push_str("):");
                    Val::from(shown_41)
                }]),
            )
            .await?;
            let mut each_42 = Each::of(world, &runs).await?;
            while let Some(thing_43) = each_42.next(world).await? {
                let r = thing_43;
                let elapsed = if world.is_true(&world.get(&r, "ended_at").await?).await? {
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            op(
                                world,
                                Op::Sub,
                                &world.get(&r, "ended_at").await?,
                                &world.get(&r, "started_at").await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?
                } else {
                    Val::None
                };
                let el = if !elapsed.is_none() {
                    {
                        let mut shown_44 = String::new();
                        shown_44 += &shown(world, &elapsed, ' ', "").await?;
                        shown_44.push_str("s");
                        Val::from(shown_44)
                    }
                } else {
                    text("active")
                };
                let outcome = {
                    let first_46 = world.get(&r, "outcome").await?;
                    if world.is_true(&first_46).await? {
                        first_46
                    } else {
                        {
                            let first_45 = world.get(&r, "status").await?;
                            if world.is_true(&first_45).await? {
                                first_45
                            } else {
                                text("active")
                            }
                        }
                    }
                };
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_47 = String::new();
                        shown_47.push_str("  #");
                        shown_47 += &shown(world, &world.get(&r, "id").await?, ' ', "<3").await?;
                        shown_47.push_str(" ");
                        shown_47 += &shown(world, &outcome, ' ', "<12").await?;
                        shown_47.push_str(" @");
                        shown_47 += &shown(
                            world,
                            &{
                                let first_48 = world.get(&r, "profile").await?;
                                if world.is_true(&first_48).await? {
                                    first_48
                                } else {
                                    text("-")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_47.push_str("  ");
                        shown_47 += &shown(world, &el, ' ', "").await?;
                        shown_47.push_str("  ");
                        shown_47 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban:_fmt_ts",
                                Args::new([world.get(&r, "started_at").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_47)
                    }]),
                )
                .await?;
                if world.is_true(&world.get(&r, "summary").await?).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_49 = String::new();
                            shown_49.push_str("        → ");
                            shown_49 += &shown(
                                world,
                                &item(
                                    world,
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &world.get(&r, "summary").await?,
                                                "splitlines",
                                                Args::default(),
                                            )
                                            .await?,
                                        &Val::Int(0),
                                    )
                                    .await?,
                                    &slice(world, Val::None, Val::Int(160), Val::None).await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_49)
                        }]),
                    )
                    .await?;
                }
                if world.is_true(&world.get(&r, "error").await?).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_50 = String::new();
                            shown_50.push_str("        ! ");
                            shown_50 += &shown(
                                world,
                                &item(
                                    world,
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &world.get(&r, "error").await?,
                                                "splitlines",
                                                Args::default(),
                                            )
                                            .await?,
                                        &Val::Int(0),
                                    )
                                    .await?,
                                    &slice(world, Val::None, Val::Int(160), Val::None).await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_50)
                        }]),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_show.<locals>.field`
fn cmd_show_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let value = locals.take("value");
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  ");
                shown_1 += &shown(
                    world,
                    &op(world, Op::Add, &label, &text(":")).await?,
                    ' ',
                    "<11",
                )
                .await?;
                shown_1 += &shown(world, &value, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_assign`
fn cmd_assign(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let profile = call(
            world,
            "hermes_cli.kanban:_none_profile",
            Args::new([world.get(&args_, "profile").await?]),
        )
        .await?;
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "assign_task",
                    Args::new([
                        conn.clone(),
                        world.get(&args_, "task_id").await?,
                        profile.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("no such task: ");
                    shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_4)
                },
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("Assigned ");
                    shown_5 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_5.push_str(" to ");
                    shown_5 += &shown(
                        world,
                        &{
                            let first_6 = profile.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("(unassigned)")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_5)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_set_model`
fn cmd_set_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut model = world.get(&args_, "model").await?;
        if !model.is_none()
            && (contains(
                world,
                &set(world, vec![text("none"), text("-"), text("null"), text("")]).await?,
                &world.call(&model, "lower", Args::default()).await?,
            )
            .await?)
        {
            model = Val::None;
        }
        let provider = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("provider"), Val::None]),
        )
        .await?;
        let mut ok_ = Val::None;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbc").await?,
                    "connect_closing",
                    Args::default(),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                ok_ = world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "set_model_override",
                        Args::new([
                            conn.clone(),
                            world.get(&args_, "task_id").await?,
                            model.clone(),
                        ])
                        .with("provider", provider.clone()),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("kanban: ");
                                    shown_6 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_6)
                                },
                                Val::Int(2),
                            ]),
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
        if !world.is_true(&ok_).await? {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("no such task: ");
                    shown_7 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await;
        }
        if world.is_true(&model).await? {
            let label = if world.is_true(&provider).await? {
                {
                    let mut shown_8 = String::new();
                    shown_8 += &shown(world, &provider, ' ', "").await?;
                    shown_8.push_str(":");
                    shown_8 += &shown(world, &model, ' ', "").await?;
                    Val::from(shown_8)
                }
            } else {
                model.clone()
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("Set model override on ");
                    shown_9 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_9.push_str(": ");
                    shown_9 += &shown(world, &label, ' ', "").await?;
                    shown_9.push_str(" (applies on next dispatch)");
                    Val::from(shown_9)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("Cleared model override on ");
                    shown_10 +=
                        &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_10.push_str(" (worker uses its profile default)");
                    Val::from(shown_10)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_reclaim`
fn cmd_reclaim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "reclaim_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]).with(
                        "reason",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("reason"), Val::None]),
                        )
                        .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("cannot reclaim ");
                    shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_4.push_str(" (not running or unknown id)");
                    Val::from(shown_4)
                },
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("Reclaimed ");
                    shown_5 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_5)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_reassign`
fn cmd_reassign(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let profile = call(
            world,
            "hermes_cli.kanban:_none_profile",
            Args::new([world.get(&args_, "profile").await?]),
        )
        .await?;
        let reclaim = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("reclaim"), Val::Bool(false)]),
            )
            .await?]),
        )
        .await?;
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "reassign_task",
                    Args::new([
                        conn.clone(),
                        world.get(&args_, "task_id").await?,
                        profile.clone(),
                    ])
                    .with("reclaim_first", reclaim.clone())
                    .with(
                        "reason",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("reason"), Val::None]),
                        )
                        .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("cannot reassign ");
                    shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_4.push_str(
                        " (unknown id, or still running — pass --reclaim to release first)",
                    );
                    Val::from(shown_4)
                },
                op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Reassigned ");
                        shown_5 +=
                            &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                        shown_5.push_str(" to ");
                        shown_5 += &shown(
                            world,
                            &{
                                let first_6 = profile.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("(unassigned)")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    },
                    &if world.is_true(&reclaim).await? {
                        text(" (claim reclaimed)")
                    } else {
                        text("")
                    },
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_rows_by_task`
fn rows_by_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let ids = locals.take("ids");
        let by = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let i = thing_3;
                new_1.put(i.clone(), list(vec![]));
            }
            new_1.done()
        };
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &list(vec![text("?")]),
                    &call(world, "builtins:len", Args::new([ids.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let mut each_4 = Each::of(
            world,
            &world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("SELECT * FROM ");
                            shown_6 += &shown(world, &table, ' ', "").await?;
                            shown_6.push_str(" WHERE task_id IN (");
                            shown_6 += &shown(world, &placeholders, ' ', "").await?;
                            shown_6.push_str(") ORDER BY id");
                            Val::from(shown_6)
                        },
                        call(world, "builtins:tuple", Args::new([ids.clone()])).await?,
                    ]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            world
                .call(
                    &world
                        .call(
                            &by,
                            "setdefault",
                            Args::new([item(world, &row, &text("task_id")).await?, list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([row.clone()]),
                )
                .await?;
        }
        Ok(by.clone())
    })
}

/// `hermes_cli.kanban:_cmd_diagnostics`
fn cmd_diagnostics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kd = world.look_up("hermes_cli.kanban_diagnostics").await?;
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let diag_config = world
            .call(
                &kd,
                "config_from_runtime_config",
                Args::new([world
                    .call(&load_config, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        let mut diags_by_task = Val::None;
        let mut tid = Val::None;
        let mut dl = Val::None;
        let mut meta = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let mut r = Val::None;
if world.is_true(&call(world, "builtins:getattr", Args::new([args_.clone(), text("task"), Val::None])).await?).await? {
let task = world.call(&world.look_up("hermes_cli.kanban:kb").await?, "get_task", Args::new([conn.clone(), world.get(&args_, "task").await?])).await?;
if task.is_none() {
return Ok(Flow::Return(call(world, "hermes_cli.kanban:_err", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("no such task: ");
shown_4 += &shown(world, &world.get(&args_, "task").await?, ' ', "").await?;
Val::from(shown_4) }])).await?));
}
diags_by_task = { let new_5 = NewDict::default();
new_5.put(world.get(&args_, "task").await?, world.call(&kd, "compute_task_diagnostics", Args::new([task.clone(), world.call(&world.look_up("hermes_cli.kanban:kb").await?, "list_events", Args::new([conn.clone(), world.get(&args_, "task").await?])).await?, world.call(&world.look_up("hermes_cli.kanban:kb").await?, "list_runs", Args::new([conn.clone(), world.get(&args_, "task").await?])).await?]).with("graph", world.call(&world.look_up("hermes_cli.kanban:kb").await?, "task_graph_context", Args::new([conn.clone(), world.get(&args_, "task").await?])).await?).with("config", diag_config.clone())).await?);
new_5.done() };
}
else {
let rows = call(world, "builtins:list", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM tasks WHERE status != 'archived'")])).await?, "fetchall", Args::default()).await?])).await?;
let ids = list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &rows).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r_2 = thing_8;
all_6.push(item(world, &r_2, &text("id")).await?);
}
all_6 });
diags_by_task = NewDict::default().done();
if world.is_true(&ids).await? {
let ev_by = call(world, "hermes_cli.kanban:_rows_by_task", Args::new([conn.clone(), text("task_events"), ids.clone()])).await?;
let run_by = call(world, "hermes_cli.kanban:_rows_by_task", Args::new([conn.clone(), text("task_runs"), ids.clone()])).await?;
let graph_by = world.call(&world.look_up("hermes_cli.kanban:kb").await?, "task_graph_contexts", Args::new([conn.clone(), ids.clone()])).await?;
let mut each_9 = Each::of(world, &rows).await?;
while let Some(thing_10) = each_9.next(world).await? {
r = thing_10;
tid = item(world, &r, &text("id")).await?;
dl = world.call(&kd, "compute_task_diagnostics", Args::new([r.clone(), world.call(&ev_by, "get", Args::new([tid.clone(), list(vec![])])).await?, world.call(&run_by, "get", Args::new([tid.clone(), list(vec![])])).await?]).with("graph", world.call(&graph_by, "get", Args::new([tid.clone()])).await?).with("config", diag_config.clone())).await?;
if world.is_true(&dl).await? {
put_item(world, &diags_by_task, &tid, dl.clone()).await?;
}
}
}
}
let sev = call(world, "builtins:getattr", Args::new([args_.clone(), text("severity"), Val::None])).await?;
if world.is_true(&sev).await? {
let floor = world.call(&world.get(&kd, "SEVERITY_ORDER").await?, "index", Args::new([sev.clone()])).await?;
let mut kept = Val::None;
diags_by_task = { let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &world.call(&diags_by_task, "items", Args::default()).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let [part_14, part_15] = unpack(world, &thing_13).await?;
let tid_2 = part_14;
let dl_2 = part_15;
if !(world.is_true(&{ kept = list({ let mut all_16 = Vec::new();
let mut each_17 = Each::of(world, &dl_2).await?;
while let Some(thing_18) = each_17.next(world).await? {
let d = thing_18;
if !(ordered(world, &world.call(&world.get(&kd, "SEVERITY_ORDER").await?, "index", Args::new([world.get(&d, "severity").await?])).await?, &floor, std::cmp::Ordering::is_ge).await?) { continue; }
all_16.push(d.clone());
}
all_16 }); kept.clone() }).await?) { continue; }
new_11.put(tid_2.clone(), kept.clone());
}
new_11.done() };
}
meta = NewDict::default().done();
if world.is_true(&diags_by_task).await? {
let placeholders = world.call(&text(","), "join", Args::new([op(world, Op::Mul, &list(vec![text("?")]), &call(world, "builtins:len", Args::new([diags_by_task.clone()])).await?).await?])).await?;
let mut each_19 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_21 = String::new();
shown_21.push_str("SELECT id, title, status, assignee FROM tasks WHERE id IN (");
shown_21 += &shown(world, &placeholders, ' ', "").await?;
shown_21.push_str(")");
Val::from(shown_21) }, call(world, "builtins:tuple", Args::new([world.call(&diags_by_task, "keys", Args::default()).await?])).await?])).await?).await?;
while let Some(thing_20) = each_19.next(world).await? {
r = thing_20;
let new_25 = { let new_22 = NewDict::default();
let mut each_23 = Each::of(world, &Val::tuple([text("title"), text("status"), text("assignee")])).await?;
while let Some(thing_24) = each_23.next(world).await? {
let k = thing_24;
new_22.put(k.clone(), item(world, &r, &k).await?);
}
new_22.done() };
put_item(world, &meta, &item(world, &r, &text("id")).await?, new_25).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let allowlist = world
            .call(
                &world.look_up("hermes_cli.kanban:kbd").await?,
                "dispatch_profile_allowlist_summary",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban:_print_json",
                Args::new([op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_26 = Vec::new();
                        let mut each_27 = Each::of(
                            world,
                            &world.call(&diags_by_task, "items", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_28) = each_27.next(world).await? {
                            let [part_29, part_30] = unpack(world, &thing_28).await?;
                            let tid_2 = part_29;
                            let dl_2 = part_30;
                            all_26.push({
                                let new_31 = NewDict::default();
                                new_31.put(text("task_id"), tid_2.clone());
                                new_31
                                    .all(
                                        &world
                                            .call(
                                                &meta,
                                                "get",
                                                Args::new([
                                                    tid_2.clone(),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                        world,
                                    )
                                    .await?;
                                new_31.put(
                                    text("diagnostics"),
                                    list({
                                        let mut all_32 = Vec::new();
                                        let mut each_33 = Each::of(world, &dl_2).await?;
                                        while let Some(thing_34) = each_33.next(world).await? {
                                            let d = thing_34;
                                            all_32.push(
                                                world.call(&d, "to_dict", Args::default()).await?,
                                            );
                                        }
                                        all_32
                                    }),
                                );
                                new_31.done()
                            });
                        }
                        all_26
                    }),
                    &list(vec![{
                        let new_35 = NewDict::default();
                        new_35.put(text("task_id"), Val::None);
                        new_35.put(text("dispatch_profiles"), allowlist.clone());
                        new_35.put(text("diagnostics"), list(vec![]));
                        new_35.done()
                    }]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_36 = String::new();
                shown_36.push_str("kanban.dispatch_profiles: ");
                shown_36 += &shown(world, &allowlist, ' ', "").await?;
                Val::from(shown_36)
            }]),
        )
        .await?;
        if !world.is_true(&diags_by_task).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No active diagnostics on this board.")]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let total = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_37 = Vec::new();
                let mut each_38 = Each::of(
                    world,
                    &world
                        .call(&diags_by_task, "values", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_39) = each_38.next(world).await? {
                    let dl_2 = thing_39;
                    all_37.push(call(world, "builtins:len", Args::new([dl_2.clone()])).await?);
                }
                all_37
            })]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_40 = String::new();
                shown_40 += &shown(world, &total, ' ', "").await?;
                shown_40.push_str(" active diagnostic(s) across ");
                shown_40 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([diags_by_task.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_40.push_str(" task(s):\n");
                Val::from(shown_40)
            }]),
        )
        .await?;
        let mut each_41 = Each::of(
            world,
            &world.call(&diags_by_task, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_42) = each_41.next(world).await? {
            let [part_43, part_44] = unpack(world, &thing_42).await?;
            tid = part_43;
            dl = part_44;
            let m = world
                .call(
                    &meta,
                    "get",
                    Args::new([tid.clone(), NewDict::default().done()]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_45 = String::new();
                    shown_45.push_str("  ");
                    shown_45 += &shown(world, &tid, ' ', "").await?;
                    shown_45.push_str("  ");
                    shown_45 += &shown(
                        world,
                        &{
                            let first_46 =
                                world.call(&m, "get", Args::new([text("status")])).await?;
                            if world.is_true(&first_46).await? {
                                first_46
                            } else {
                                text("?")
                            }
                        },
                        ' ',
                        "8s",
                    )
                    .await?;
                    shown_45.push_str("  @");
                    shown_45 += &shown(
                        world,
                        &{
                            let first_47 =
                                world.call(&m, "get", Args::new([text("assignee")])).await?;
                            if world.is_true(&first_47).await? {
                                first_47
                            } else {
                                text("(unassigned)")
                            }
                        },
                        ' ',
                        "18s",
                    )
                    .await?;
                    shown_45.push_str("  ");
                    shown_45 += &shown(
                        world,
                        &{
                            let first_48 =
                                world.call(&m, "get", Args::new([text("title")])).await?;
                            if world.is_true(&first_48).await? {
                                first_48
                            } else {
                                text("(untitled)")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_45)
                }]),
            )
            .await?;
            call(
                world,
                "hermes_cli.kanban:_print_diagnostics",
                Args::new([dl.clone(), text("    ")]).with("with_kind", Val::Bool(true)),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_link`
fn cmd_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let expected_child_run_id = if equal(
            world,
            &world.get(&args_, "child_id").await?,
            &call(
                world,
                "os:environ.get",
                Args::new([text("HERMES_KANBAN_TASK")]),
            )
            .await?,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.kanban:_worker_run_id_for",
                Args::new([world.get(&args_, "child_id").await?]),
            )
            .await?
        } else {
            Val::None
        };
        let mut gated = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            gated = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "link_tasks",
                    Args::new([
                        conn.clone(),
                        world.get(&args_, "parent_id").await?,
                        world.get(&args_, "child_id").await?,
                    ])
                    .with("expected_child_run_id", expected_child_run_id.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Linked ");
                shown_4 += &shown(world, &world.get(&args_, "parent_id").await?, ' ', "").await?;
                shown_4.push_str(" -> ");
                shown_4 += &shown(world, &world.get(&args_, "child_id").await?, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        if world.is_true(&gated).await? {
            call(world, "builtins:print", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("Note: ");
shown_5 += &shown(world, &world.get(&args_, "child_id").await?, ' ', "").await?;
shown_5.push_str(" was ready and is now todo — parent ");
shown_5 += &shown(world, &world.get(&args_, "parent_id").await?, ' ', "").await?;
shown_5.push_str(" is not done yet. The ready -> running claim re-checks parents, so the child only runs after the parent completes; use `hermes kanban unlink ");
shown_5 += &shown(world, &world.get(&args_, "parent_id").await?, ' ', "").await?;
shown_5.push_str(" ");
shown_5 += &shown(world, &world.get(&args_, "child_id").await?, ' ', "").await?;
shown_5.push_str("` to run it now.");
Val::from(shown_5) }])).await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_unlink`
fn cmd_unlink(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "unlink_tasks",
                    Args::new([
                        conn.clone(),
                        world.get(&args_, "parent_id").await?,
                        world.get(&args_, "child_id").await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("No such link: ");
                    shown_4 +=
                        &shown(world, &world.get(&args_, "parent_id").await?, ' ', "").await?;
                    shown_4.push_str(" -> ");
                    shown_4 +=
                        &shown(world, &world.get(&args_, "child_id").await?, ' ', "").await?;
                    Val::from(shown_4)
                },
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("Unlinked ");
                    shown_5 +=
                        &shown(world, &world.get(&args_, "parent_id").await?, ' ', "").await?;
                    shown_5.push_str(" -> ");
                    shown_5 +=
                        &shown(world, &world.get(&args_, "child_id").await?, ' ', "").await?;
                    Val::from(shown_5)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_claim`
fn cmd_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut task = Val::None;
        let mut workspace = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            task = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "claim_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?])
                        .with("ttl_seconds", world.get(&args_, "ttl").await?),
                )
                .await?;
            if task.is_none() {
                let existing = world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "get_task",
                        Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                    )
                    .await?;
                if existing.is_none() {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("no such task: ");
                                shown_4 +=
                                    &shown(world, &world.get(&args_, "task_id").await?, ' ', "")
                                        .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    ));
                }
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("cannot claim ");
                            shown_5 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "")
                                .await?;
                            shown_5.push_str(": status=");
                            shown_5 +=
                                &shown(world, &world.get(&existing, "status").await?, ' ', "")
                                    .await?;
                            shown_5.push_str(" lock=");
                            shown_5 += &shown(
                                world,
                                &{
                                    let first_6 = world.get(&existing, "claim_lock").await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("(none)")
                                    }
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                ));
            }
            workspace = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbw").await?,
                    "resolve_workspace",
                    Args::new([task.clone()]),
                )
                .await?;
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kbw").await?,
                    "set_workspace_path",
                    Args::new([
                        conn.clone(),
                        world.get(&task, "id").await?,
                        call(world, "builtins:str", Args::new([workspace.clone()])).await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("Claimed ");
                shown_7 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                shown_7.push_str("\nWorkspace: ");
                shown_7 += &shown(world, &workspace, ' ', "").await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_comment`
fn cmd_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut body = world
            .call(
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world.get(&args_, "text").await?]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.get(&args_, "max_len").await?.is_none() {
            if ordered(
                world,
                &world.get(&args_, "max_len").await?,
                &Val::Int(1),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return call(
                    world,
                    "hermes_cli.kanban:_err",
                    Args::new([text("kanban: --max-len must be positive"), Val::Int(2)]),
                )
                .await;
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([body.clone()])).await?,
                &world.get(&args_, "max_len").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                let suffix = {
                    let mut shown_1 = String::new();
                    shown_1.push_str("\n\n[trimmed to ");
                    shown_1 += &shown(world, &world.get(&args_, "max_len").await?, ' ', "").await?;
                    shown_1.push_str(" chars by --max-len]");
                    Val::from(shown_1)
                };
                body = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &item(
                                world,
                                &body,
                                &slice(
                                    world,
                                    Val::None,
                                    call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            Val::Int(0),
                                            op(
                                                world,
                                                Op::Sub,
                                                &world.get(&args_, "max_len").await?,
                                                &call(
                                                    world,
                                                    "builtins:len",
                                                    Args::new([suffix.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "rstrip",
                            Args::default(),
                        )
                        .await?,
                    &suffix,
                )
                .await?;
            }
        }
        let author = {
            let first_2 = world.get(&args_, "author").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?
            }
        };
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = entered_5;
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "add_comment",
                    Args::new([
                        conn.clone(),
                        world.get(&args_, "task_id").await?,
                        author.clone(),
                        body.clone(),
                    ]),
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
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("Comment added to ");
                shown_6 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                Val::from(shown_6)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_attach`
fn cmd_attach(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mimetypes = world.look_up("mimetypes").await?;
        call(
            world,
            "hermes_cli.kanban:_worker_run_id_for",
            Args::new([world.get(&args_, "task_id").await?]),
        )
        .await?;
        let src = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban:Path",
                    Args::new([world.get(&args_, "path").await?]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(&world.call(&src, "is_file", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("kanban: no such file: ");
                    shown_1 += &shown(world, &src, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await;
        }
        let data = world.call(&src, "read_bytes", Args::default()).await?;
        let name = {
            let first_2 = world.get(&args_, "name").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world.get(&src, "name").await?
            }
        };
        let content_type = {
            let first_3 = world.get(&args_, "content_type").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                item(
                    world,
                    &world
                        .call(&mimetypes, "guess_type", Args::new([name.clone()]))
                        .await?,
                    &Val::Int(0),
                )
                .await?
            }
        };
        let uploaded_by = {
            let first_4 = world.get(&args_, "author").await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?
            }
        };
        let mut att_id = Val::None;
        let mut done_5 = block(async {
            let scope_6 = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbc").await?,
                    "connect_closing",
                    Args::default(),
                )
                .await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                let conn = entered_8;
                att_id = world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "store_attachment_bytes",
                        Args::new([
                            conn.clone(),
                            world.get(&args_, "task_id").await?,
                            name.clone(),
                            data.clone(),
                        ])
                        .with("content_type", content_type.clone())
                        .with("uploaded_by", uploaded_by.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_5 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "AttachmentTooLarge",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_9.clone());
                done_5 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("kanban: ");
                                shown_10 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_10)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_11 = String::new();
                shown_11.push_str("Attached ");
                shown_11 += &shown(world, &name, ' ', "").await?;
                shown_11.push_str(" to ");
                shown_11 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                shown_11.push_str(" (attachment ");
                shown_11 += &shown(world, &att_id, ' ', "").await?;
                shown_11.push_str(", ");
                shown_11 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_11.push_str(" bytes)");
                Val::from(shown_11)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_attachments`
fn cmd_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut atts = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            if world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?
                .is_none()
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("no such task: ");
                            shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "")
                                .await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                ));
            }
            atts = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_attachments",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([
                        args_.clone(),
                        list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(world, &atts).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let a_2 = thing_7;
                                all_5.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_obj_dict",
                                        Args::new([
                                            a_2.clone(),
                                            world
                                                .look_up("hermes_cli.kanban:_ATTACHMENT_FIELDS")
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_5
                        }),
                    ])
                    .with("ascii", Val::Bool(true)),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        if !world.is_true(&atts).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("No attachments on ");
                    shown_8 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("Attachments on ");
                shown_9 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                shown_9.push_str(":");
                Val::from(shown_9)
            }]),
        )
        .await?;
        let mut each_10 = Each::of(world, &atts).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let a = thing_11;
            let ct = {
                let first_12 = world.get(&a, "content_type").await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    text("-")
                }
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_13 = String::new();
                    shown_13.push_str("  [");
                    shown_13 += &shown(world, &world.get(&a, "id").await?, ' ', "").await?;
                    shown_13.push_str("] ");
                    shown_13 += &shown(world, &world.get(&a, "filename").await?, ' ', "").await?;
                    shown_13.push_str("  (");
                    shown_13 += &shown(world, &world.get(&a, "size").await?, ' ', "").await?;
                    shown_13.push_str(" bytes, ");
                    shown_13 += &shown(world, &ct, ' ', "").await?;
                    shown_13.push_str(", by ");
                    shown_13 += &shown(
                        world,
                        &{
                            let first_14 = world.get(&a, "uploaded_by").await?;
                            if world.is_true(&first_14).await? {
                                first_14
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_13.push_str(")");
                    Val::from(shown_13)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("        ");
                    shown_15 +=
                        &shown(world, &world.get(&a, "stored_path").await?, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_attach_rm`
fn cmd_attach_rm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut removed = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            removed = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "delete_attachment",
                    Args::new([conn.clone(), world.get(&args_, "attachment_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if removed.is_none() {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("no such attachment: ");
                    shown_4 +=
                        &shown(world, &world.get(&args_, "attachment_id").await?, ' ', "").await?;
                    Val::from(shown_4)
                }]),
            )
            .await;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("Deleted attachment ");
                shown_5 +=
                    &shown(world, &world.get(&args_, "attachment_id").await?, ' ', "").await?;
                shown_5.push_str(" (");
                shown_5 += &shown(world, &world.get(&removed, "filename").await?, ' ', "").await?;
                shown_5.push_str(") from ");
                shown_5 += &shown(world, &world.get(&removed, "task_id").await?, ' ', "").await?;
                Val::from(shown_5)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_worker_run_id_for`
fn worker_run_id_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let env_tid = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_KANBAN_TASK")]),
        )
        .await?;
        if world.is_true(&env_tid).await? && (!equal(world, &env_tid, &task_id).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("worker is scoped to task ");
                        shown_1 += &shown(world, &env_tid, ' ', "").await?;
                        shown_1.push_str("; refusing to mutate ");
                        shown_1 += &shown(world, &task_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let raw = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_KANBAN_RUN_ID")]),
        )
        .await?;
        if (!equal(
            world,
            &call(
                world,
                "os:environ.get",
                Args::new([text("HERMES_KANBAN_TASK")]),
            )
            .await?,
            &task_id,
        )
        .await?)
            || !world.is_true(&raw).await?
        {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([raw.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_goal_mode_handoff_rejection`
fn goal_mode_handoff_rejection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let evidence = locals.take("evidence");
        if task.is_none() || !(world.is_true(&world.get(&task, "goal_mode").await?).await?) {
            return Ok(Val::tuple([text("done"), Val::None]));
        }
        let mut client = Val::None;
        let mut model = Val::None;
        let mut done_1 = block(async {
            let get_text_auxiliary_client = world
                .look_up("agent.auxiliary_client:get_text_auxiliary_client")
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &get_text_auxiliary_client,
                        "__call__",
                        Args::new([text("goal_judge")]),
                    )
                    .await?,
            )
            .await?;
            client = part_2;
            model = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let [part_5, part_6] =
                        unpack(world, &Val::tuple([Val::None, Val::None])).await?;
                    client = part_5;
                    model = part_6;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if client.is_none() || !world.is_true(&model).await? {
            return Ok(Val::tuple([text("done"), Val::None]));
        }
        let judge_goal = world.look_up("hermes_cli.goals:judge_goal").await?;
        let [part_7, part_8, part_9] = unpack(
            world,
            &Val::tuple([text("done"), text(""), Val::Bool(false)]),
        )
        .await?;
        let mut verdict = part_7;
        let mut reason = part_8;
        let mut transport_failed = part_9;
        let mut logging = Val::None;
        let mut done_10 = block(async {
            let get_affinity_scope = world
                .look_up("agent.portal_tags:get_affinity_scope")
                .await?;
            let reset_affinity_scope = world
                .look_up("agent.portal_tags:reset_affinity_scope")
                .await?;
            let set_affinity_scope = world
                .look_up("agent.portal_tags:set_affinity_scope")
                .await?;
            let affinity_token = if world
                .is_true(
                    &world
                        .call(&get_affinity_scope, "__call__", Args::default())
                        .await?,
                )
                .await?
            {
                Val::None
            } else {
                world
                    .call(
                        &set_affinity_scope,
                        "__call__",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("kanban:");
                            shown_11 +=
                                &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?
            };
            let done_12 = block(async {
                let mut _unused = Val::None;
                let [part_15, part_16, part_17, part_18, part_19] = unpack(
                    world,
                    &world
                        .call(
                            &judge_goal,
                            "__call__",
                            Args::default()
                                .with(
                                    "goal",
                                    world
                                        .call(
                                            &{
                                                let mut shown_13 = String::new();
                                                shown_13 += &shown(
                                                    world,
                                                    &world.get(&task, "title").await?,
                                                    ' ',
                                                    "",
                                                )
                                                .await?;
                                                shown_13.push_str("\n\n");
                                                shown_13 += &shown(
                                                    world,
                                                    &{
                                                        let first_14 =
                                                            world.get(&task, "body").await?;
                                                        if world.is_true(&first_14).await? {
                                                            first_14
                                                        } else {
                                                            text("")
                                                        }
                                                    },
                                                    ' ',
                                                    "",
                                                )
                                                .await?;
                                                Val::from(shown_13)
                                            },
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .with(
                                    "last_response",
                                    world.call(&evidence, "strip", Args::default()).await?,
                                ),
                        )
                        .await?,
                )
                .await?;
                verdict = part_15;
                reason = part_16;
                _unused = part_17;
                _unused = part_18;
                transport_failed = part_19;
                Ok(Flow::Next)
            })
            .await;
            let end_20 = block(async {
                if !affinity_token.is_none() {
                    world
                        .call(
                            &reset_affinity_scope,
                            "__call__",
                            Args::new([affinity_token.clone()]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_20 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_12? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_21) = &done_10 {
            let error_21 = error_21.clone();
            if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                let judge_exc = Val::from(error_21.clone());
                done_10 = block(async {
                    logging = world.look_up("logging").await?;
                    world
                        .call(
                            &world
                                .call(
                                    &logging,
                                    "getLogger",
                                    Args::new([text("hermes_cli.kanban")]),
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("goal judge check failed, allowing lifecycle handoff: %s"),
                                judge_exc.clone(),
                            ])
                            .with("exc_info", error_21.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&transport_failed).await? {
            logging = world.look_up("logging").await?;
            world
                .call(
                    &world
                        .call(
                            &logging,
                            "getLogger",
                            Args::new([text("hermes_cli.kanban")]),
                        )
                        .await?,
                    "warning",
                    Args::new([
                        text("goal judge unreachable (%s), allowing lifecycle handoff"),
                        reason.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::tuple([text("done"), Val::None]));
        }
        Ok(Val::tuple([
            verdict.clone(),
            if equal(world, &verdict, &text("done")).await? {
                Val::None
            } else {
                reason.clone()
            },
        ]))
    })
}

/// `hermes_cli.kanban:_goal_gate_error`
fn goal_gate_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let tid = locals.take("tid");
        let evidence = locals.take("evidence");
        let handoff = locals.take("handoff");
        let blocked_hint = locals.take("blocked_hint");
        let continue_hint = locals.take("continue_hint");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_goal_mode_handoff_rejection",
                Args::new([
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban:kb").await?,
                            "get_task",
                            Args::new([conn.clone(), tid.clone()]),
                        )
                        .await?,
                    evidence.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let verdict = part_1;
        let rejection = part_2;
        if contains(
            world,
            &Val::tuple([text("blocked"), text("needs_user"), text("needs_external")]),
            &verdict,
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("kanban: goal ");
                shown_3 += &shown(world, &handoff, ' ', "").await?;
                shown_3.push_str(" of ");
                shown_3 += &shown(world, &tid, ' ', "").await?;
                shown_3.push_str(" rejected: judge ruled the goal unachievable — ");
                shown_3 += &shown(world, &rejection, ' ', "").await?;
                shown_3.push_str(". ");
                shown_3 += &shown(world, &blocked_hint, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        if !rejection.is_none() {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("kanban: goal ");
                shown_4 += &shown(world, &handoff, ' ', "").await?;
                shown_4.push_str(" of ");
                shown_4 += &shown(world, &tid, ' ', "").await?;
                shown_4.push_str(" rejected by judge: ");
                shown_4 += &shown(world, &rejection, ' ', "").await?;
                shown_4.push_str(". ");
                shown_4 += &shown(world, &continue_hint, ' ', "").await?;
                Val::from(shown_4)
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_complete`
fn cmd_complete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_require_ids",
                Args::new([args_.get()]),
            )
            .await?,
        )
        .await?;
        let ids = part_1;
        let mut rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let summary = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([args_.get(), text("summary"), Val::None]),
            )
            .await?,
        );
        let raw_meta = call(
            world,
            "builtins:getattr",
            Args::new([args_.get(), text("metadata"), Val::None]),
        )
        .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([ids.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (world.is_true(&summary.get()).await? || world.is_true(&raw_meta).await?)
        {
            return call(world, "hermes_cli.kanban:_err", Args::new([text("kanban: --summary / --metadata are per-task and can't be used with multiple ids (would apply the same handoff to every task). Complete tasks one at a time, or drop the flags for the bulk close."), Val::Int(2)])).await;
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_parse_metadata_flag",
                Args::new([raw_meta.clone()]),
            )
            .await?,
        )
        .await?;
        let metadata = Shared::of(part_3);
        rc = part_4;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let fail_msg = Shared::of(NewDict::default().done());
        let scope_5 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let conn = Shared::of(entered_7);
            let op_ = world.closure(
                "hermes_cli.kanban:_cmd_complete.<locals>.op",
                &[],
                cmd_complete_op,
                vec![Param {
                    name: "tid",
                    kind: "",
                    default: None,
                }],
                &[
                    ("args", &args_),
                    ("conn", &conn),
                    ("fail_msg", &fail_msg),
                    ("metadata", &metadata),
                    ("summary", &summary),
                ],
            );
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        op_.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_complete.<locals>.<lambda>",
                            &[],
                            cmd_complete_lambda,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                        world.get(&fail_msg.get(), "__getitem__").await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_complete.<locals>.op`
fn cmd_complete_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let args_ = locals.shared("args");
        let conn = locals.shared("conn");
        let fail_msg = locals.shared("fail_msg");
        let metadata = locals.shared("metadata");
        let summary = locals.shared("summary");
        let gate_err = call(world, "hermes_cli.kanban:_goal_gate_error", Args::new([conn.get(), tid.clone(), world.call(&{ let first_2 = summary.get();
if world.is_true(&first_2).await? { first_2 } else { { let first_1 = world.get(&args_.get(), "result").await?;
if world.is_true(&first_1).await? { first_1 } else { text("") } } } }, "strip", Args::default()).await?, text("completion"), text("Re-scope with kanban edit, or record the block with kanban block instead of completing."), text("Provide evidence matching the task's acceptance criteria.")])).await?;
        if world.is_true(&gate_err).await? {
            let new_3 = gate_err.clone();
            put_item(world, &fail_msg.get(), &tid, new_3).await?;
            return Ok(Val::Bool(false));
        }
        let new_5 = {
            let mut shown_4 = String::new();
            shown_4.push_str("cannot complete ");
            shown_4 += &shown(world, &tid, ' ', "").await?;
            shown_4.push_str(" (unknown id or terminal state)");
            Val::from(shown_4)
        };
        put_item(world, &fail_msg.get(), &tid, new_5).await?;
        let mut done = Val::None;
        let mut done_6 = block(async {
            done = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "complete_task",
                    Args::new([conn.get(), tid.clone()])
                        .with("result", world.get(&args_.get(), "result").await?)
                        .with("summary", summary.get())
                        .with("metadata", metadata.get())
                        .with(
                            "expected_run_id",
                            call(
                                world,
                                "hermes_cli.kanban:_worker_run_id_for",
                                Args::new([tid.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "force",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.get(), text("force"), Val::Bool(false)]),
                                )
                                .await?]),
                            )
                            .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "LiveClaimError",
                    )
                    .await?,
            )
            .await?
            {
                done_6 = block(async {
let new_9 = { let mut shown_8 = String::new();
shown_8.push_str("cannot complete ");
shown_8 += &shown(world, &tid, ' ', "").await?;
shown_8.push_str(": a live worker is running it. Wait for the worker, `hermes kanban reclaim ");
shown_8 += &shown(world, &tid, ' ', "").await?;
shown_8.push_str("` to release it, or re-run with --force to close its run and complete anyway.");
Val::from(shown_8) };
put_item(world, &fail_msg.get(), &tid, new_9).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            } else if takes(
                world,
                &error_7,
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "EmptyCompletionError",
                    )
                    .await?,
            )
            .await?
            {
                let empty_err = Val::from(error_7.clone());
                done_6 = block(async {
let new_11 = { let mut shown_10 = String::new();
shown_10.push_str("cannot complete ");
shown_10 += &shown(world, &tid, ' ', "").await?;
shown_10.push_str(": ");
shown_10 += &shown(world, &empty_err, ' ', "").await?;
shown_10.push_str(". Pass --result/--summary describing what was done (an empty completion is not evidence).");
Val::from(shown_10) };
put_item(world, &fail_msg.get(), &tid, new_11).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&done).await? {
            let blockers = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "unsatisfied_parents",
                    Args::new([conn.get(), tid.clone()]),
                )
                .await?;
            if world.is_true(&blockers).await? {
                let detail = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_12 = Vec::new();
                            let mut each_13 = Each::of(world, &blockers).await?;
                            while let Some(thing_14) = each_13.next(world).await? {
                                let [part_15, part_16] = unpack(world, &thing_14).await?;
                                let pid = part_15;
                                let status = part_16;
                                all_12.push({
                                    let mut shown_17 = String::new();
                                    shown_17 += &shown(world, &pid, ' ', "").await?;
                                    shown_17.push_str(" (");
                                    shown_17 += &shown(world, &status, ' ', "").await?;
                                    shown_17.push_str(")");
                                    Val::from(shown_17)
                                });
                            }
                            all_12
                        })]),
                    )
                    .await?;
                let new_19 = {
                    let mut shown_18 = String::new();
                    shown_18.push_str("cannot complete ");
                    shown_18 += &shown(world, &tid, ' ', "").await?;
                    shown_18.push_str(": unsatisfied parent dependencies: ");
                    shown_18 += &shown(world, &detail, ' ', "").await?;
                    shown_18.push_str(
                        "; complete the parents first, or `hermes kanban unlink <parent> ",
                    );
                    shown_18 += &shown(world, &tid, ' ', "").await?;
                    shown_18.push_str("`.");
                    Val::from(shown_18)
                };
                put_item(world, &fail_msg.get(), &tid, new_19).await?;
            }
        }
        Ok(done.clone())
    })
}

/// `hermes_cli.kanban:_cmd_complete.<locals>.<lambda>`
fn cmd_complete_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Completed ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_edit`
fn cmd_edit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let result = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("result"), Val::None]),
        )
        .await?;
        let raw_metadata = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("metadata"), Val::None]),
        )
        .await?;
        let summary = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("summary"), Val::None]),
        )
        .await?;
        let title = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("title"), Val::None]),
        )
        .await?;
        let body = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("body"), Val::None]),
        )
        .await?;
        let priority = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("priority"), Val::None]),
        )
        .await?;
        if result.is_none() && (!summary.is_none() || !raw_metadata.is_none()) {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban edit: --summary and --metadata require --result"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        if {
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    title.clone(),
                    body.clone(),
                    priority.clone(),
                    result.clone(),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let value = thing_4;
                if !value.is_none() {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        } {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban edit: provide --title, --body, --priority, or --result"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let [part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_parse_metadata_flag",
                Args::new([raw_metadata.clone()]),
            )
            .await?,
        )
        .await?;
        let metadata = part_5;
        let rc = part_6;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let mut ok_ = Val::None;
        let scope_7 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
            let conn = entered_9;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "edit_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?])
                        .with("title", title.clone())
                        .with("body", body.clone())
                        .with("priority", priority.clone())
                        .with("result", result.clone())
                        .with("summary", summary.clone())
                        .with("metadata", metadata.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([
                ok_.clone(),
                {
                    let mut shown_10 = String::new();
                    shown_10.push_str("cannot edit ");
                    shown_10 +=
                        &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_10.push_str(" (unknown id, or --result used on a task that is not done)");
                    Val::from(shown_10)
                },
                {
                    let mut shown_11 = String::new();
                    shown_11.push_str("Edited ");
                    shown_11 +=
                        &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_11)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_commented`
fn commented(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let reason = locals.shared("reason");
        let author = locals.shared("author");
        let prefix = locals.shared("prefix");
        let op_ = locals.shared("op");
        let run = world.closure(
            "hermes_cli.kanban:_commented.<locals>.run",
            &[],
            commented_run,
            vec![Param {
                name: "tid",
                kind: "",
                default: None,
            }],
            &[
                ("author", &author),
                ("conn", &conn),
                ("op", &op_),
                ("prefix", &prefix),
                ("reason", &reason),
            ],
        );
        Ok(run.clone())
    })
}

/// `hermes_cli.kanban:_commented.<locals>.run`
fn commented_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let author = locals.shared("author");
        let conn = locals.shared("conn");
        let op_ = locals.shared("op");
        let prefix = locals.shared("prefix");
        let reason = locals.shared("reason");
        if world.is_true(&reason.get()).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "add_comment",
                    Args::new([conn.get(), tid.clone(), author.get(), {
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &prefix.get(), ' ', "").await?;
                        shown_1.push_str(": ");
                        shown_1 += &shown(world, &reason.get(), ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?;
        }
        world
            .call(&op_.get(), "__call__", Args::new([tid.clone()]))
            .await
    })
}

/// `hermes_cli.kanban:_cmd_block`
fn cmd_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let reason = Shared::of(
            call(
                world,
                "hermes_cli.kanban:_joined_words",
                Args::new([world.get(&args_, "reason").await?]),
            )
            .await?,
        );
        let kind = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("kind"), Val::None]),
            )
            .await?,
        );
        let author = call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?;
        let ids = call(
            world,
            "hermes_cli.kanban:_bulk_ids",
            Args::new([args_.clone()]),
        )
        .await?;
        let suffix = Shared::of(if world.is_true(&reason.get()).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(": ");
                shown_1 += &shown(world, &reason.get(), ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        });
        let scope_2 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let conn = Shared::of(entered_4);
            let ok_msg = world.closure(
                "hermes_cli.kanban:_cmd_block.<locals>.ok_msg",
                &[],
                cmd_block_ok_msg,
                vec![Param {
                    name: "tid",
                    kind: "",
                    default: None,
                }],
                &[("conn", &conn), ("kind", &kind), ("suffix", &suffix)],
            );
            let op_ = call(
                world,
                "hermes_cli.kanban:_commented",
                Args::new([
                    conn.get(),
                    reason.get(),
                    author.clone(),
                    text("BLOCKED"),
                    world.closure(
                        "hermes_cli.kanban:_cmd_block.<locals>.<lambda>",
                        &[],
                        cmd_block_lambda,
                        vec![Param {
                            name: "tid",
                            kind: "",
                            default: None,
                        }],
                        &[("conn", &conn), ("kind", &kind), ("reason", &reason)],
                    ),
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        op_.clone(),
                        ok_msg.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_block.<locals>.<lambda>",
                            &[],
                            cmd_block_lambda_2,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_block.<locals>.ok_msg`
fn cmd_block_ok_msg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        let kind = locals.shared("kind");
        let suffix = locals.shared("suffix");
        let landed = world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "get_task",
                Args::new([conn.get(), tid.clone()]),
            )
            .await?;
        let where_ = if world.is_true(&landed).await? {
            world.get(&landed, "status").await?
        } else {
            text("blocked")
        };
        if equal(world, &where_, &text("todo")).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &tid, ' ', "").await?;
                shown_1.push_str(" → todo (dependency wait)");
                shown_1 += &shown(world, &suffix.get(), ' ', "").await?;
                Val::from(shown_1)
            });
        }
        if (equal(world, &kind.get(), &text("dependency")).await?)
            && (equal(world, &where_, &text("blocked")).await?)
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Blocked ");
                shown_2 += &shown(world, &tid, ' ', "").await?;
                shown_2.push_str(" as needs_input (no open parent to wait on)");
                shown_2 += &shown(world, &suffix.get(), ' ', "").await?;
                Val::from(shown_2)
            });
        }
        if equal(world, &where_, &text("triage")).await? {
            let verdict = if equal(
                world,
                &if world.is_true(&landed).await? {
                    world.get(&landed, "block_kind").await?
                } else {
                    kind.get()
                },
                &text("needs_input"),
            )
            .await?
            {
                text("needs a human decision")
            } else {
                text("orchestration attention needed")
            };
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &tid, ' ', "").await?;
                shown_3.push_str(" → triage (unblock loop detected — ");
                shown_3 += &shown(world, &verdict, ' ', "").await?;
                shown_3.push_str(")");
                shown_3 += &shown(world, &suffix.get(), ' ', "").await?;
                Val::from(shown_3)
            });
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("Blocked ");
            shown_4 += &shown(world, &tid, ' ', "").await?;
            shown_4 += &shown(world, &suffix.get(), ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.kanban:_cmd_block.<locals>.<lambda>`
fn cmd_block_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        let kind = locals.shared("kind");
        let reason = locals.shared("reason");
        Ok(world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "block_task",
                Args::new([conn.get(), tid.clone()])
                    .with("reason", reason.get())
                    .with("kind", kind.get())
                    .with(
                        "expected_run_id",
                        call(
                            world,
                            "hermes_cli.kanban:_worker_run_id_for",
                            Args::new([tid.clone()]),
                        )
                        .await?,
                    ),
            )
            .await?)
    })
}

/// `hermes_cli.kanban:_cmd_block.<locals>.<lambda>`
fn cmd_block_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot block ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_schedule`
fn cmd_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let resolve_deadline = world
            .look_up("hermes_cli.kanban_db_schedule:resolve_deadline")
            .await?;
        let reason = Shared::of(
            call(
                world,
                "hermes_cli.kanban:_joined_words",
                Args::new([world.get(&args_, "reason").await?]),
            )
            .await?,
        );
        let until = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("until"), Val::None]),
            )
            .await?,
        );
        let mut done_1 = block(async {
            world
                .call(
                    &resolve_deadline,
                    "__call__",
                    Args::new([reason.get(), until.get()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban:_err",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("kanban schedule: ");
                                shown_3 += &shown(world, &e, ' ', "").await?;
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
        let author = call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?;
        let ids = call(
            world,
            "hermes_cli.kanban:_bulk_ids",
            Args::new([args_.clone()]),
        )
        .await?;
        let suffix = Shared::of(if world.is_true(&reason.get()).await? {
            {
                let mut shown_4 = String::new();
                shown_4.push_str(": ");
                shown_4 += &shown(world, &reason.get(), ' ', "").await?;
                Val::from(shown_4)
            }
        } else {
            text("")
        });
        let scope_5 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let conn = Shared::of(entered_7);
            let op_ = call(
                world,
                "hermes_cli.kanban:_commented",
                Args::new([
                    conn.get(),
                    reason.get(),
                    author.clone(),
                    text("SCHEDULED"),
                    world.closure(
                        "hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>",
                        &[],
                        cmd_schedule_lambda,
                        vec![Param {
                            name: "tid",
                            kind: "",
                            default: None,
                        }],
                        &[("conn", &conn), ("reason", &reason), ("until", &until)],
                    ),
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        op_.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>",
                            &[],
                            cmd_schedule_lambda_2,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[("suffix", &suffix)],
                        ),
                        world.closure(
                            "hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>",
                            &[],
                            cmd_schedule_lambda_3,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>`
fn cmd_schedule_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        let reason = locals.shared("reason");
        let until = locals.shared("until");
        Ok(world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "schedule_task",
                Args::new([conn.get(), tid.clone()])
                    .with("reason", reason.get())
                    .with(
                        "expected_run_id",
                        call(
                            world,
                            "hermes_cli.kanban:_worker_run_id_for",
                            Args::new([tid.clone()]),
                        )
                        .await?,
                    )
                    .with("until", until.get()),
            )
            .await?)
    })
}

/// `hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>`
fn cmd_schedule_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let suffix = locals.shared("suffix");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Scheduled ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1 += &shown(world, &suffix.get(), ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_schedule.<locals>.<lambda>`
fn cmd_schedule_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot schedule ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_unblock`
fn cmd_unblock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_KANBAN_TASK")]),
                )
                .await?,
            )
            .await?
        {
            return call(world, "hermes_cli.kanban:_err", Args::new([text("kanban unblock is orchestrator-only; workers must hand off their assigned task")])).await;
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_require_ids",
                Args::new([args_.clone()]),
            )
            .await?,
        )
        .await?;
        let ids = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let reason = call(
            world,
            "hermes_cli.kanban:_stripped_or_none",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("reason"), Val::None]),
            )
            .await?]),
        )
        .await?;
        let author = if world.is_true(&reason).await? {
            call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?
        } else {
            Val::None
        };
        let suffix = Shared::of(if world.is_true(&reason).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str(": ");
                shown_3 += &shown(world, &reason, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            text("")
        });
        let scope_4 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
            let conn = Shared::of(entered_6);
            let op_ = call(
                world,
                "hermes_cli.kanban:_commented",
                Args::new([
                    conn.get(),
                    reason.clone(),
                    author.clone(),
                    text("UNBLOCK"),
                    world.closure(
                        "hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>",
                        &[],
                        cmd_unblock_lambda,
                        vec![Param {
                            name: "tid",
                            kind: "",
                            default: None,
                        }],
                        &[("conn", &conn)],
                    ),
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        op_.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>",
                            &[],
                            cmd_unblock_lambda_2,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[("suffix", &suffix)],
                        ),
                        world.closure(
                            "hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>",
                            &[],
                            cmd_unblock_lambda_3,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>`
fn cmd_unblock_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        Ok(world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "unblock_task",
                Args::new([conn.get(), tid.clone()]),
            )
            .await?)
    })
}

/// `hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>`
fn cmd_unblock_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let suffix = locals.shared("suffix");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Unblocked ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1 += &shown(world, &suffix.get(), ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_unblock.<locals>.<lambda>`
fn cmd_unblock_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot unblock ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1.push_str(" (not blocked/scheduled?)");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_request_review`
fn cmd_request_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let tid = world.get(&args_, "task_id").await?;
        let summary = call(
            world,
            "hermes_cli.kanban:_stripped_or_none",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("summary"), Val::None]),
            )
            .await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_parse_metadata_flag",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("metadata"), Val::None]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        let metadata = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = entered_5;
            let gate_err = call(
                world,
                "hermes_cli.kanban:_goal_gate_error",
                Args::new([
                    conn.clone(),
                    tid.clone(),
                    {
                        let first_6 = summary.clone();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            text("")
                        }
                    },
                    text("review handoff"),
                    text("Record the block with kanban block instead of requesting review."),
                    text("Provide acceptance evidence matching the task."),
                ]),
            )
            .await?;
            if world.is_true(&gate_err).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([gate_err.clone()]),
                    )
                    .await?,
                ));
            }
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "request_review",
                        Args::new([conn.clone(), tid.clone()])
                            .with("summary", summary.clone())
                            .with("metadata", metadata.clone())
                            .with(
                                "reviewer",
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.clone(), text("reviewer"), Val::None]),
                                )
                                .await?,
                            )
                            .with(
                                "expected_run_id",
                                call(
                                    world,
                                    "hermes_cli.kanban:_worker_run_id_for",
                                    Args::new([tid.clone()]),
                                )
                                .await?,
                            )
                            .with(
                                "force",
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([args_.clone(), text("force"), Val::Bool(false)]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            )
                            .with("with_reason", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            let ok_ = part_7;
            let reason = part_8;
            if !world.is_true(&ok_).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("cannot request review for ");
                            shown_9 += &shown(world, &tid, ' ', "").await?;
                            shown_9.push_str(": ");
                            shown_9 += &shown(
                                world,
                                &{
                                    let first_10 = reason.clone();
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        text("not running/ready?")
                                    }
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                ));
            }
            let persisted_run = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "latest_run",
                    Args::new([conn.clone(), tid.clone()]),
                )
                .await?;
            let display_summary = if world.is_true(&persisted_run).await? {
                world.get(&persisted_run, "summary").await?
            } else {
                Val::None
            };
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_11 = String::new();
                        shown_11.push_str("Requested review for ");
                        shown_11 += &shown(world, &tid, ' ', "").await?;
                        Val::from(shown_11)
                    },
                    &if world.is_true(&display_summary).await? {
                        {
                            let mut shown_12 = String::new();
                            shown_12.push_str(": ");
                            shown_12 += &shown(world, &display_summary, ' ', "").await?;
                            Val::from(shown_12)
                        }
                    } else {
                        text("")
                    },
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
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_request_changes`
fn cmd_request_changes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let tid = world.get(&args_, "task_id").await?;
        let reason = world
            .call(
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world.get(&args_, "reason").await?]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "request_changes",
                        Args::new([conn.clone(), tid.clone()])
                            .with("reason", reason.clone())
                            .with(
                                "expected_run_id",
                                call(
                                    world,
                                    "hermes_cli.kanban:_worker_run_id_for",
                                    Args::new([tid.clone()]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
            )
            .await?;
            let ok_ = part_4;
            let detail = part_5;
            if !world.is_true(&ok_).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("cannot request changes for ");
                            shown_6 += &shown(world, &tid, ' ', "").await?;
                            shown_6.push_str(": ");
                            shown_6 += &shown(
                                world,
                                &{
                                    let first_7 = detail.clone();
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("invalid review state")
                                    }
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                ));
            }
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_8 = String::new();
                        shown_8.push_str("Requested changes for ");
                        shown_8 += &shown(world, &tid, ' ', "").await?;
                        Val::from(shown_8)
                    },
                    &if world.is_true(&detail).await? {
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("; routed to ");
                            shown_9 += &shown(world, &detail, ' ', "").await?;
                            Val::from(shown_9)
                        }
                    } else {
                        text("")
                    },
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_reopen_review`
fn cmd_reopen_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_require_ids",
                Args::new([args_.clone()]),
            )
            .await?,
        )
        .await?;
        let ids = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let reason = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("reason"), Val::None]),
            )
            .await?,
        );
        if !reason.get().is_none() {
            reason.set({
                let first_3 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &world.look_up("hermes_cli.kanban:kb").await?,
                                    "redact_review_value",
                                    Args::new([world
                                        .call(&reason.get(), "strip", Args::default())
                                        .await?]),
                                )
                                .await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            });
        }
        let author = Shared::of(if world.is_true(&reason.get()).await? {
            call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?
        } else {
            Val::None
        });
        let suffix = Shared::of(if world.is_true(&reason.get()).await? {
            {
                let mut shown_4 = String::new();
                shown_4.push_str(": ");
                shown_4 += &shown(world, &reason.get(), ' ', "").await?;
                Val::from(shown_4)
            }
        } else {
            text("")
        });
        let scope_5 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let conn = Shared::of(entered_7);
            let op_ = world.closure(
                "hermes_cli.kanban:_cmd_reopen_review.<locals>.op",
                &[],
                cmd_reopen_review_op,
                vec![Param {
                    name: "tid",
                    kind: "",
                    default: None,
                }],
                &[("author", &author), ("conn", &conn), ("reason", &reason)],
            );
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        op_.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_reopen_review.<locals>.<lambda>",
                            &[],
                            cmd_reopen_review_lambda,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[("suffix", &suffix)],
                        ),
                        world.closure(
                            "hermes_cli.kanban:_cmd_reopen_review.<locals>.<lambda>",
                            &[],
                            cmd_reopen_review_lambda_2,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_reopen_review.<locals>.op`
fn cmd_reopen_review_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let author = locals.shared("author");
        let conn = locals.shared("conn");
        let reason = locals.shared("reason");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban:kb").await?,
                        "reopen_review_task",
                        Args::new([conn.get(), tid.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&reason.get()).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "add_comment",
                    Args::new([
                        conn.get(),
                        tid.clone(),
                        {
                            let first_1 = author.get();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("operator")
                            }
                        },
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("CHANGES REQUESTED: ");
                            shown_2 += &shown(world, &reason.get(), ' ', "").await?;
                            Val::from(shown_2)
                        },
                    ]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban:_cmd_reopen_review.<locals>.<lambda>`
fn cmd_reopen_review_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let suffix = locals.shared("suffix");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Reopened ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1 += &shown(world, &suffix.get(), ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_reopen_review.<locals>.<lambda>`
fn cmd_reopen_review_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot reopen ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1.push_str(" (not in review?)");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_promote`
fn cmd_promote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let reason = call(
            world,
            "hermes_cli.kanban:_joined_words",
            Args::new([world.get(&args_, "reason").await?]),
        )
        .await?;
        let author = call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?;
        let ids = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban:_bulk_ids",
                        Args::new([args_.clone()]),
                    )
                    .await?]),
                )
                .await?]),
        )
        .await?;
        let dry_run = call(
            world,
            "builtins:bool",
            Args::new([world.get(&args_, "dry_run").await?]),
        )
        .await?;
        let results = list(vec![]);
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let mut each_4 = Each::of(world, &ids).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let tid = thing_5;
                let [part_6, part_7] = unpack(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban:kb").await?,
                            "promote_task",
                            Args::new([conn.clone(), tid.clone()])
                                .with("actor", author.clone())
                                .with("reason", reason.clone())
                                .with("dry_run", dry_run.clone()),
                        )
                        .await?,
                )
                .await?;
                let ok_ = part_6;
                let err = part_7;
                world
                    .call(
                        &results,
                        "append",
                        Args::new([{
                            let new_8 = NewDict::default();
                            new_8.put(text("task_id"), tid.clone());
                            new_8.put(text("promoted"), ok_.clone());
                            new_8.put(text("dry_run"), dry_run.clone());
                            new_8.put(text("reason"), reason.clone());
                            new_8.put(text("error"), err.clone());
                            new_8.done()
                        }]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let failed = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &results).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let r_2 = thing_11;
                if !(!(world
                    .is_true(&item(world, &r_2, &text("promoted")).await?)
                    .await?))
                {
                    continue;
                }
                all_9.push(r_2.clone());
            }
            all_9
        });
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban:_print_json",
                Args::new([
                    if equal(
                        world,
                        &call(world, "builtins:len", Args::new([results.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?
                    {
                        item(world, &results, &Val::Int(0)).await?
                    } else {
                        results.clone()
                    },
                ]),
            )
            .await?;
            return Ok(if !world.is_true(&failed).await? {
                Val::Int(0)
            } else {
                Val::Int(1)
            });
        }
        let tag = if world.is_true(&dry_run).await? {
            text(" (dry)")
        } else {
            text("")
        };
        let label = if world.is_true(&dry_run).await? {
            text("Would promote")
        } else {
            text("Promoted")
        };
        let suffix = if world.is_true(&reason).await? {
            {
                let mut shown_12 = String::new();
                shown_12.push_str(": ");
                shown_12 += &shown(world, &reason, ' ', "").await?;
                Val::from(shown_12)
            }
        } else {
            text("")
        };
        let mut each_13 = Each::of(world, &results).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let r = thing_14;
            if world
                .is_true(&item(world, &r, &text("promoted")).await?)
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15 += &shown(world, &label, ' ', "").await?;
                        shown_15.push_str(" ");
                        shown_15 +=
                            &shown(world, &item(world, &r, &text("task_id")).await?, ' ', "")
                                .await?;
                        shown_15.push_str(" -> ready");
                        shown_15 += &shown(world, &tag, ' ', "").await?;
                        shown_15 += &shown(world, &suffix, ' ', "").await?;
                        Val::from(shown_15)
                    }]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("cannot promote ");
                        shown_16 +=
                            &shown(world, &item(world, &r, &text("task_id")).await?, ' ', "")
                                .await?;
                        shown_16.push_str(": ");
                        shown_16 +=
                            &shown(world, &item(world, &r, &text("error")).await?, ' ', "").await?;
                        Val::from(shown_16)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
        }
        Ok(if !world.is_true(&failed).await? {
            Val::Int(0)
        } else {
            Val::Int(1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_archive`
fn cmd_archive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let ids = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = world.get(&args_, "task_ids").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let purge_ids = call(
            world,
            "builtins:list",
            Args::new([{
                let first_2 = call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("purge_ids"), Val::None]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if world.is_true(&ids).await? && world.is_true(&purge_ids).await? {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([text(
                    "choose either task_ids to archive or --rm archived task_ids",
                )]),
            )
            .await;
        }
        if !world.is_true(&ids).await? && !world.is_true(&purge_ids).await? {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([text("at least one task_id is required")]),
            )
            .await;
        }
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = Shared::of(entered_5);
            if world.is_true(&purge_ids).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_bulk_apply",
                        Args::new([
                            purge_ids.clone(),
                            world.closure(
                                "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                                &[],
                                cmd_archive_lambda,
                                vec![Param {
                                    name: "tid",
                                    kind: "",
                                    default: None,
                                }],
                                &[("conn", &conn)],
                            ),
                            world.closure(
                                "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                                &[],
                                cmd_archive_lambda_2,
                                vec![Param {
                                    name: "tid",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                            world.closure(
                                "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                                &[],
                                cmd_archive_lambda_3,
                                vec![Param {
                                    name: "tid",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                        ]),
                    )
                    .await?,
                ));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban:_bulk_apply",
                    Args::new([
                        ids.clone(),
                        world.closure(
                            "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                            &[],
                            cmd_archive_lambda_4,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[("conn", &conn)],
                        ),
                        world.closure(
                            "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                            &[],
                            cmd_archive_lambda_5,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                        world.closure(
                            "hermes_cli.kanban:_cmd_archive.<locals>.<lambda>",
                            &[],
                            cmd_archive_lambda_6,
                            vec![Param {
                                name: "tid",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        Ok(world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "delete_archived_task",
                Args::new([conn.get(), tid.clone()]),
            )
            .await?)
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Deleted ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot delete ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            shown_1.push_str(" (must already be archived)");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        let conn = locals.shared("conn");
        Ok(world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "archive_task",
                Args::new([conn.get(), tid.clone()]),
            )
            .await?)
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Archived ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_archive.<locals>.<lambda>`
fn cmd_archive_lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tid = locals.take("tid");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("cannot archive ");
            shown_1 += &shown(world, &tid, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban:_cmd_stats`
fn cmd_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut stats = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            stats = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "board_stats",
                    Args::new([conn.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([args_.clone(), stats.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        call(world, "builtins:print", Args::new([text("By status:")])).await?;
        let mut each_4 = Each::of(
            world,
            &world
                .call(
                    &world
                        .get(
                            &world.look_up("hermes_cli.kanban:kanban_workflow").await?,
                            "DEFAULT_WORKFLOW",
                        )
                        .await?,
                    "keys",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let k = thing_5;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("  ");
                    shown_6 += &shown(world, &k, ' ', "8s").await?;
                    shown_6.push_str("  ");
                    shown_6 += &shown(
                        world,
                        &world
                            .call(
                                &item(world, &stats, &text("by_status")).await?,
                                "get",
                                Args::new([k.clone(), Val::Int(0)]),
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
        }
        if world
            .is_true(&item(world, &stats, &text("by_assignee")).await?)
            .await?
        {
            call(world, "builtins:print", Args::new([text("\nBy assignee:")])).await?;
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &item(world, &stats, &text("by_assignee")).await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let who = part_9;
                let counts = part_10;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  ");
                        shown_11 += &shown(world, &who, ' ', "20s").await?;
                        shown_11.push_str("  ");
                        shown_11 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban:_fmt_counts",
                                Args::new([counts.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            }
        }
        let age = item(world, &stats, &text("oldest_ready_age_seconds")).await?;
        if !age.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_12 = String::new();
                    shown_12.push_str("\nOldest ready task age: ");
                    shown_12 += &shown(
                        world,
                        &call(world, "builtins:int", Args::new([age.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_12.push_str("s");
                    Val::from(shown_12)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_caller_identity_for_target`
fn caller_identity_for_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let user_id = locals.take("user_id");
        let user_id_alt = locals.take("user_id_alt");
        if world.is_true(&user_id).await? || world.is_true(&user_id_alt).await? {
            return Ok(Val::tuple([user_id.clone(), user_id_alt.clone()]));
        }
        let get_session_env = world
            .look_up("gateway.session_context:get_session_env")
            .await?;
        if (!equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(
                                &get_session_env,
                                "__call__",
                                Args::new([text("HERMES_SESSION_PLATFORM"), text("")]),
                            )
                            .await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = platform.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &get_session_env,
                            "__call__",
                            Args::new([text("HERMES_SESSION_CHAT_ID"), text("")]),
                        )
                        .await?]),
                )
                .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = chat_id.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            )
            .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &get_session_env,
                            "__call__",
                            Args::new([text("HERMES_SESSION_THREAD_ID"), text("")]),
                        )
                        .await?]),
                )
                .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = thread_id.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([user_id.clone(), user_id_alt.clone()]));
        }
        Ok(Val::tuple([
            {
                let first_4 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_USER_ID"), text("")]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            },
            {
                let first_5 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_USER_ID_ALT"), text("")]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::None
                }
            },
        ]))
    })
}

/// `hermes_cli.kanban:_cmd_notify_subscribe`
fn cmd_notify_subscribe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let delivery_metadata = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([
                        text("parent_chat_id"),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("parent_chat_id"), Val::None]),
                        )
                        .await?,
                    ]),
                    Val::tuple([
                        text("guild_id"),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("guild_id"), Val::None]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !world.is_true(&value).await? {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        let resolve_subscribe_thread = world
            .look_up("hermes_cli.kanban_notify_thread:resolve_subscribe_thread")
            .await?;
        let mut thread_id = Val::None;
        let scope_6 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_8 = enter(world, &scope_6).await?;
        let done_7 = block(async {
            let conn = entered_8;
            if world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?
                .is_none()
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban:_err",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("no such task: ");
                            shown_9 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "")
                                .await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                ));
            }
            thread_id = world
                .call(
                    &resolve_subscribe_thread,
                    "__call__",
                    Args::new([conn.clone(), args_.clone()]),
                )
                .await?;
            let [part_10, part_11] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban:_caller_identity_for_target",
                    Args::new([
                        world.get(&args_, "platform").await?,
                        world.get(&args_, "chat_id").await?,
                        thread_id.clone(),
                        world.get(&args_, "user_id").await?,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("user_id_alt"), Val::None]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            let user_id = part_10;
            let user_id_alt = part_11;
            world
                .call(
                    &world.look_up("hermes_cli.kanban:kbn").await?,
                    "add_notify_sub",
                    Args::new([conn.clone()])
                        .with("task_id", world.get(&args_, "task_id").await?)
                        .with("platform", world.get(&args_, "platform").await?)
                        .with("chat_id", world.get(&args_, "chat_id").await?)
                        .with("chat_type", world.get(&args_, "chat_type").await?)
                        .with("thread_id", thread_id.clone())
                        .with("user_id", user_id.clone())
                        .with("user_id_alt", user_id_alt.clone())
                        .with("notifier_profile", {
                            let first_12 = world.get(&args_, "notifier_profile").await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                call(world, "hermes_cli.kanban:_profile_author", Args::default())
                                    .await?
                            }
                        })
                        .with(
                            "delivery_mode",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("delivery_mode"), Val::None]),
                            )
                            .await?,
                        )
                        .with("delivery_metadata", {
                            let first_13 = delivery_metadata.clone();
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                Val::None
                            }
                        }),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_14 = String::new();
                        shown_14.push_str("Subscribed ");
                        shown_14 +=
                            &shown(world, &world.get(&args_, "platform").await?, ' ', "").await?;
                        shown_14.push_str(":");
                        shown_14 +=
                            &shown(world, &world.get(&args_, "chat_id").await?, ' ', "").await?;
                        Val::from(shown_14)
                    },
                    &if world.is_true(&thread_id).await? {
                        {
                            let mut shown_15 = String::new();
                            shown_15.push_str(":");
                            shown_15 += &shown(world, &thread_id, ' ', "").await?;
                            Val::from(shown_15)
                        }
                    } else {
                        text("")
                    },
                )
                .await?,
                &{
                    let mut shown_16 = String::new();
                    shown_16.push_str(" to ");
                    shown_16 +=
                        &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    Val::from(shown_16)
                },
            )
            .await?]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_notify_list`
fn cmd_notify_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut subs = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            subs = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbn").await?,
                    "list_notify_subs",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([args_.clone(), subs.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        if !world.is_true(&subs).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("(no subscriptions)")]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let mut each_4 = Each::of(world, &subs).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let s = thing_5;
            let thr = if world
                .is_true(
                    &world
                        .call(&s, "get", Args::new([text("thread_id")]))
                        .await?,
                )
                .await?
            {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str(":");
                    shown_6 +=
                        &shown(world, &item(world, &s, &text("thread_id")).await?, ' ', "").await?;
                    Val::from(shown_6)
                }
            } else {
                text("")
            };
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    {
                        let first_7 = world
                            .call(&s, "get", Args::new([text("delivery_mode")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            text("notify")
                        }
                    },
                    {
                        let first_8 = world
                            .call(&s, "get", Args::new([text("chat_type")]))
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            text("dm")
                        }
                    },
                ]),
            )
            .await?;
            let dmode = part_9;
            let ctype = part_10;
            let extras = world
                .call(
                    &text(""),
                    "join",
                    Args::new([Val::tuple([
                        if world
                            .is_true(
                                &world
                                    .call(&s, "get", Args::new([text("notifier_profile")]))
                                    .await?,
                            )
                            .await?
                        {
                            {
                                let mut shown_11 = String::new();
                                shown_11.push_str("  owner=");
                                shown_11 += &shown(
                                    world,
                                    &item(world, &s, &text("notifier_profile")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_11)
                            }
                        } else {
                            text("")
                        },
                        if equal(world, &ctype, &text("dm")).await? {
                            text("")
                        } else {
                            {
                                let mut shown_12 = String::new();
                                shown_12.push_str("  chat_type=");
                                shown_12 += &shown(world, &ctype, ' ', "").await?;
                                Val::from(shown_12)
                            }
                        },
                        if world
                            .is_true(
                                &world
                                    .call(&s, "get", Args::new([text("user_id_alt")]))
                                    .await?,
                            )
                            .await?
                        {
                            {
                                let mut shown_13 = String::new();
                                shown_13.push_str("  user_id_alt=");
                                shown_13 += &shown(
                                    world,
                                    &item(world, &s, &text("user_id_alt")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_13)
                            }
                        } else {
                            text("")
                        },
                        if equal(world, &dmode, &text("notify")).await? {
                            text("")
                        } else {
                            {
                                let mut shown_14 = String::new();
                                shown_14.push_str("  mode=");
                                shown_14 += &shown(world, &dmode, ' ', "").await?;
                                Val::from(shown_14)
                            }
                        },
                    ])]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("  ");
                    shown_15 +=
                        &shown(world, &item(world, &s, &text("task_id")).await?, ' ', "10s")
                            .await?;
                    shown_15.push_str("  ");
                    shown_15 +=
                        &shown(world, &item(world, &s, &text("platform")).await?, ' ', "").await?;
                    shown_15.push_str(":");
                    shown_15 +=
                        &shown(world, &item(world, &s, &text("chat_id")).await?, ' ', "").await?;
                    shown_15 += &shown(world, &thr, ' ', "").await?;
                    shown_15.push_str("  (since event ");
                    shown_15 += &shown(
                        world,
                        &item(world, &s, &text("last_event_id")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_15.push_str(")");
                    shown_15 += &shown(world, &extras, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_notify_unsubscribe`
fn cmd_notify_unsubscribe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let resolve_unsubscribe_thread = world
            .look_up("hermes_cli.kanban_notify_thread:resolve_unsubscribe_thread")
            .await?;
        let mut ok_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kbn").await?,
                    "remove_notify_sub",
                    Args::new([conn.clone()])
                        .with("task_id", world.get(&args_, "task_id").await?)
                        .with("platform", world.get(&args_, "platform").await?)
                        .with("chat_id", world.get(&args_, "chat_id").await?)
                        .with(
                            "thread_id",
                            world
                                .call(
                                    &resolve_unsubscribe_thread,
                                    "__call__",
                                    Args::new([conn.clone(), args_.clone()]),
                                )
                                .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban:_ok_or_err",
            Args::new([ok_.clone(), text("(no such subscription)"), {
                let mut shown_4 = String::new();
                shown_4.push_str("Unsubscribed from ");
                shown_4 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_log`
fn cmd_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let content = world
            .call(
                &world.look_up("hermes_cli.kanban:kb").await?,
                "read_worker_log",
                Args::new([world.get(&args_, "task_id").await?])
                    .with("tail_bytes", world.get(&args_, "tail").await?),
            )
            .await?;
        if content.is_none() {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("(no log for ");
                    shown_1 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_1.push_str(" — task may not have spawned yet)");
                    Val::from(shown_1)
                }]),
            )
            .await;
        }
        call(world, "sys:stdout.write", Args::new([content.clone()])).await?;
        if !(world
            .is_true(
                &world
                    .call(&content, "endswith", Args::new([text("\n")]))
                    .await?,
            )
            .await?)
        {
            call(world, "sys:stdout.write", Args::new([text("\n")])).await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_runs`
fn cmd_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban:_run_state_kwargs",
                Args::new([args_.clone(), text("runs")]),
            )
            .await?,
        )
        .await?;
        let rsk = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let mut runs = Val::None;
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = entered_5;
            runs = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "list_runs",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?])
                        .all_named(&rsk, world)
                        .await?,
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
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban:_json_out",
                    Args::new([
                        args_.clone(),
                        list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &runs).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let r_2 = thing_8;
                                all_6.push(
                                    call(
                                        world,
                                        "hermes_cli.kanban:_obj_dict",
                                        Args::new([
                                            r_2.clone(),
                                            world
                                                .look_up("hermes_cli.kanban:_RUNS_RUN_FIELDS")
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_6
                        }),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        if !world.is_true(&runs).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("(no runs yet for ");
                    shown_9 += &shown(world, &world.get(&args_, "task_id").await?, ' ', "").await?;
                    shown_9.push_str(")");
                    Val::from(shown_9)
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10 += &shown(world, &text("#"), ' ', "3s").await?;
                shown_10.push_str("  ");
                shown_10 += &shown(world, &text("OUTCOME"), ' ', "12s").await?;
                shown_10.push_str("  ");
                shown_10 += &shown(world, &text("PROFILE"), ' ', "16s").await?;
                shown_10.push_str("  ");
                shown_10 += &shown(world, &text("ELAPSED"), ' ', ">8s").await?;
                shown_10.push_str("  STARTED");
                Val::from(shown_10)
            }]),
        )
        .await?;
        let mut each_11 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([runs.clone(), Val::Int(1)]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let i = part_13;
            let r = part_14;
            let end = {
                let first_15 = world.get(&r, "ended_at").await?;
                if world.is_true(&first_15).await? {
                    first_15
                } else {
                    call(
                        world,
                        "builtins:int",
                        Args::new([call(world, "time:time", Args::default()).await?]),
                    )
                    .await?
                }
            };
            let elapsed = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(0),
                    op(world, Op::Sub, &end, &world.get(&r, "started_at").await?).await?,
                ]),
            )
            .await?;
            let el = if ordered(world, &elapsed, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
                {
                    let mut shown_16 = String::new();
                    shown_16 += &shown(world, &elapsed, ' ', "").await?;
                    shown_16.push_str("s");
                    Val::from(shown_16)
                }
            } else {
                if ordered(world, &elapsed, &Val::Int(3600), std::cmp::Ordering::is_lt).await? {
                    {
                        let mut shown_17 = String::new();
                        shown_17 += &shown(
                            world,
                            &op(world, Op::Floor, &elapsed, &Val::Int(60)).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_17.push_str("m");
                        Val::from(shown_17)
                    }
                } else {
                    {
                        let mut shown_18 = String::new();
                        shown_18 += &shown(
                            world,
                            &op(world, Op::Div, &elapsed, &Val::Int(3600)).await?,
                            ' ',
                            ".1f",
                        )
                        .await?;
                        shown_18.push_str("h");
                        Val::from(shown_18)
                    }
                }
            };
            let outcome = {
                let first_19 = world.get(&r, "outcome").await?;
                if world.is_true(&first_19).await? {
                    first_19
                } else {
                    if !(world.is_true(&world.get(&r, "ended_at").await?).await?) {
                        text("(running)")
                    } else {
                        world.get(&r, "status").await?
                    }
                }
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_20 = String::new();
                    shown_20 += &shown(world, &i, ' ', "3d").await?;
                    shown_20.push_str("  ");
                    shown_20 += &shown(world, &outcome, ' ', "12s").await?;
                    shown_20.push_str("  ");
                    shown_20 += &shown(
                        world,
                        &{
                            let first_21 = world.get(&r, "profile").await?;
                            if world.is_true(&first_21).await? {
                                first_21
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "16s",
                    )
                    .await?;
                    shown_20.push_str("  ");
                    shown_20 += &shown(world, &el, ' ', ">8s").await?;
                    shown_20.push_str("  ");
                    shown_20 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban:_fmt_ts",
                            Args::new([world.get(&r, "started_at").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_20)
                }]),
            )
            .await?;
            if world.is_true(&world.get(&r, "summary").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("     → ");
                        shown_22 += &shown(
                            world,
                            &item(
                                world,
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &world.get(&r, "summary").await?,
                                            "splitlines",
                                            Args::default(),
                                        )
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                &slice(world, Val::None, Val::Int(100), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_22)
                    }]),
                )
                .await?;
            }
            if world.is_true(&world.get(&r, "error").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_23 = String::new();
                        shown_23.push_str("     ✖ ");
                        shown_23 += &shown(
                            world,
                            &item(
                                world,
                                &world.get(&r, "error").await?,
                                &slice(world, Val::None, Val::Int(100), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_23)
                    }]),
                )
                .await?;
            }
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_cmd_context`
fn cmd_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut text_ = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            text_ = world
                .call(
                    &world.look_up("hermes_cli.kanban:kb").await?,
                    "build_worker_context",
                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:print", Args::new([text_.clone()])).await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban:_run_triage_sweep`
fn run_triage_sweep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let verb = locals.take("verb");
        let mod_ = locals.take("mod");
        let run_one = locals.take("run_one");
        let json_key = locals.take("json_key");
        let json_fields = locals.take("json_fields");
        let human_ok = locals.take("human_ok");
        let all_flag = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("all_triage"), Val::Bool(false)]),
            )
            .await?]),
        )
        .await?;
        let author = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("author"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.kanban:_profile_author", Args::default()).await?
            }
        };
        let want_json = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("json"), Val::Bool(false)]),
            )
            .await?]),
        )
        .await?;
        let tenant = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("tenant"), Val::None]),
        )
        .await?;
        if world.is_true(&world.get(&args_, "task_id").await?).await?
            && world.is_true(&all_flag).await?
        {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    text("kanban: pass either a task id OR --all, not both"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut ids = Val::None;
        if world.is_true(&all_flag).await? {
            ids = world
                .call(
                    &mod_,
                    "list_triage_ids",
                    Args::default().with("tenant", tenant.clone()),
                )
                .await?;
            if !world.is_true(&ids).await? {
                if world.is_true(&want_json).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "json:dumps",
                            Args::new([{
                                let new_2 = NewDict::default();
                                new_2.put(json_key.clone(), Val::Int(0));
                                new_2.put(text("total"), Val::Int(0));
                                new_2.done()
                            }]),
                        )
                        .await?]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &text("No triage tasks"),
                                &if world.is_true(&tenant).await? {
                                    {
                                        let mut shown_3 = String::new();
                                        shown_3.push_str(" for tenant ");
                                        shown_3 += &shown(world, &tenant, 'r', "").await?;
                                        Val::from(shown_3)
                                    }
                                } else {
                                    text("")
                                },
                            )
                            .await?,
                            &text("."),
                        )
                        .await?]),
                    )
                    .await?;
                }
                return Ok(Val::Int(0));
            }
        } else if world.is_true(&world.get(&args_, "task_id").await?).await? {
            ids = list(vec![world.get(&args_, "task_id").await?]);
        } else {
            return call(
                world,
                "hermes_cli.kanban:_err",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("kanban: ");
                        shown_4 += &shown(world, &verb, ' ', "").await?;
                        shown_4.push_str(" requires a task id or --all");
                        Val::from(shown_4)
                    },
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let mut ok_count = Val::Int(0);
        let mut each_5 = Each::of(world, &ids).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let tid = thing_6;
            let outcome = world
                .call(
                    &run_one,
                    "__call__",
                    Args::new([tid.clone()]).with("author", author.clone()),
                )
                .await?;
            if world.is_true(&world.get(&outcome, "ok").await?).await? {
                ok_count = change(world, Op::Add, &ok_count, &Val::Int(1)).await?;
            }
            if world.is_true(&want_json).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban:_obj_dict",
                            Args::new([outcome.clone(), json_fields.clone()]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?;
            } else if world.is_true(&world.get(&outcome, "ok").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([world
                        .call(&human_ok, "__call__", Args::new([outcome.clone()]))
                        .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("kanban: ");
                        shown_7 += &shown(world, &verb, ' ', "").await?;
                        shown_7.push_str(" ");
                        shown_7 +=
                            &shown(world, &world.get(&outcome, "task_id").await?, ' ', "").await?;
                        shown_7.push_str(": ");
                        shown_7 +=
                            &shown(world, &world.get(&outcome, "reason").await?, ' ', "").await?;
                        Val::from(shown_7)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
        }
        if !world.is_true(&all_flag).await? {
            return Ok(if equal(world, &ok_count, &Val::Int(1)).await? {
                Val::Int(0)
            } else {
                Val::Int(1)
            });
        }
        Ok(
            if (ordered(world, &ok_count, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                || !world.is_true(&ids).await?
            {
                Val::Int(0)
            } else {
                Val::Int(1)
            },
        )
    })
}

/// `hermes_cli.kanban:_retitled_suffix`
fn retitled_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let outcome = locals.take("outcome");
        Ok(
            if world
                .is_true(&world.get(&outcome, "new_title").await?)
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" — retitled: ");
                    shown_1 +=
                        &shown(world, &world.get(&outcome, "new_title").await?, 'r', "").await?;
                    Val::from(shown_1)
                }
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.kanban:_cmd_specify`
fn cmd_specify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let spec = world.look_up("hermes_cli.kanban_specify").await?;
        call(
            world,
            "hermes_cli.kanban:_run_triage_sweep",
            Args::new([
                args_.clone(),
                text("specify"),
                spec.clone(),
                world.get(&spec, "specify_task").await?,
                text("specified"),
                Val::tuple([
                    text("task_id"),
                    text("ok"),
                    text("reason"),
                    text("new_title"),
                ]),
                world.closure(
                    "hermes_cli.kanban:_cmd_specify.<locals>.<lambda>",
                    &[],
                    cmd_specify_lambda,
                    vec![Param {
                        name: "o",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:_cmd_specify.<locals>.<lambda>`
fn cmd_specify_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let o = locals.take("o");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Specified ");
            shown_1 += &shown(world, &world.get(&o, "task_id").await?, ' ', "").await?;
            shown_1.push_str(" → todo");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.kanban:_retitled_suffix",
                    Args::new([o.clone()]),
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

/// `hermes_cli.kanban:_decompose_ok_line`
fn decompose_ok_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let o = locals.take("o");
        if world.is_true(&world.get(&o, "fanout").await?).await?
            && world.is_true(&world.get(&o, "child_ids").await?).await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("Decomposed ");
                shown_1 += &shown(world, &world.get(&o, "task_id").await?, ' ', "").await?;
                shown_1.push_str(" → ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&o, "child_ids").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" children (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([world.get(&o, "child_ids").await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("); root promoted to todo");
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Specified ");
            shown_2 += &shown(world, &world.get(&o, "task_id").await?, ' ', "").await?;
            shown_2.push_str(" → todo (no fanout)");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.kanban:_retitled_suffix",
                    Args::new([o.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.kanban:_cmd_decompose`
fn cmd_decompose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let decomp = world.look_up("hermes_cli.kanban_decompose").await?;
        call(
            world,
            "hermes_cli.kanban:_run_triage_sweep",
            Args::new([
                args_.clone(),
                text("decompose"),
                decomp.clone(),
                world.get(&decomp, "decompose_task").await?,
                text("decomposed"),
                Val::tuple([
                    text("task_id"),
                    text("ok"),
                    text("reason"),
                    text("fanout"),
                    text("child_ids"),
                    text("new_title"),
                ]),
                world
                    .look_up("hermes_cli.kanban:_decompose_ok_line")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban:run_slash`
fn run_slash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rest = locals.take("rest");
        let io = world.look_up("io").await?;
        let tokens = Shared::of(list(vec![]));
        if world.is_true(&rest).await?
            && world
                .is_true(&world.call(&rest, "strip", Args::default()).await?)
                .await?
        {
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "shlex:split",
                    Args::new([rest.clone()]).with(
                        "posix",
                        Val::Bool(
                            equal(world, &world.look_up("os:name").await?, &text("posix")).await?,
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let mut tok = thing_2;
                if (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([tok.clone()])).await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &tok, &Val::Int(0)).await?,
                        &item(world, &tok, &Val::Int(-1)).await?,
                    )
                    .await?)
                    && (contains(
                        world,
                        &Val::tuple([text("'"), text("\"")]),
                        &item(world, &tok, &Val::Int(0)).await?,
                    )
                    .await?)
                {
                    tok = item(
                        world,
                        &tok,
                        &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                    )
                    .await?;
                }
                world
                    .call(&tokens.get(), "append", Args::new([tok.clone()]))
                    .await?;
            }
        }
        if !world.is_true(&tokens.get()).await?
            || (contains(
                world,
                &set(
                    world,
                    vec![text("help"), text("--help"), text("-h"), text("?")],
                )
                .await?,
                &item(world, &tokens.get(), &Val::Int(0)).await?,
            )
            .await?)
        {
            return world.look_up("hermes_cli.kanban:_SLASH_KANBAN_HELP").await;
        }
        let wrap = call(
            world,
            "argparse:ArgumentParser",
            Args::default()
                .with("prog", text("/kanban-wrap"))
                .with("add_help", Val::Bool(false)),
        )
        .await?;
        world.set(&wrap, "exit_on_error", Val::Bool(false)).await?;
        let kanban_parser = Shared::of(
            call(
                world,
                "hermes_cli.kanban:build_parser",
                Args::new([world
                    .call(
                        &wrap,
                        "add_subparsers",
                        Args::default().with("dest", text("_top")),
                    )
                    .await?]),
            )
            .await?,
        );
        let new_3 = text("/kanban");
        world.set(&kanban_parser.get(), "prog", new_3).await?;
        let new_4 = Val::Bool(false);
        world
            .set(&kanban_parser.get(), "exit_on_error", new_4)
            .await?;
        let subparsers = Shared::of(list({
            let mut all_5 = Vec::new();
            let mut each_6 =
                Each::of(world, &world.get(&kanban_parser.get(), "_actions").await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let a = thing_7;
                if !(world
                    .is_instance(&a, &world.look_up("argparse:_SubParsersAction").await?)
                    .await?)
                {
                    continue;
                }
                all_5.push(a.clone());
            }
            all_5
        }));
        let mut name = Val::None;
        let mut choice = Val::None;
        let mut each_8 = Each::of(world, &subparsers.get()).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let action = thing_9;
            let mut each_10 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&action, "choices").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                name = part_12;
                choice = part_13;
                world
                    .set(&choice, "prog", {
                        let mut shown_14 = String::new();
                        shown_14.push_str("/kanban ");
                        shown_14 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_14)
                    })
                    .await?;
                world
                    .set(&choice, "exit_on_error", Val::Bool(false))
                    .await?;
            }
        }
        let usage_for_error = world.closure(
            "hermes_cli.kanban:run_slash.<locals>._usage_for_error",
            &[],
            run_slash_usage_for_error,
            vec![],
            &[
                ("kanban_parser", &kanban_parser),
                ("subparsers", &subparsers),
                ("tokens", &tokens),
            ],
        );
        let [part_15, part_16] = unpack(
            world,
            &Val::tuple([
                world.call(&io, "StringIO", Args::default()).await?,
                world.call(&io, "StringIO", Args::default()).await?,
            ]),
        )
        .await?;
        let buf_out = part_15;
        let buf_err = part_16;
        let mut args_ = Val::None;
        let mut exc = Val::None;
        let mut out = Val::None;
        let mut err = Val::None;
        let mut done_17 = block(async {
            let scope_18 = call(
                world,
                "contextlib:redirect_stdout",
                Args::new([buf_out.clone()]),
            )
            .await?;
            enter(world, &scope_18).await?;
            let done_19 = block(async {
                let scope_20 = call(
                    world,
                    "contextlib:redirect_stderr",
                    Args::new([buf_err.clone()]),
                )
                .await?;
                enter(world, &scope_20).await?;
                let done_21 = block(async {
                    args_ = world
                        .call(
                            &kanban_parser.get(),
                            "parse_args",
                            Args::new([tokens.get()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_20, done_21).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_18, done_19).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_22) = &done_17 {
            let error_22 = error_22.clone();
            if takes(world, &error_22, &world.name("builtins:SystemExit")?).await? {
                exc = Val::from(error_22.clone());
                done_17 = block(async {
                    let [part_23, part_24] = unpack(
                        world,
                        &Val::tuple([
                            world
                                .call(
                                    &world.call(&buf_out, "getvalue", Args::default()).await?,
                                    "rstrip",
                                    Args::default(),
                                )
                                .await?,
                            world
                                .call(
                                    &world.call(&buf_err, "getvalue", Args::default()).await?,
                                    "rstrip",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                    out = part_23;
                    err = part_24;
                    if (contains(
                        world,
                        &set(world, vec![Val::Int(0), Val::None]).await?,
                        &world.get(&exc, "code").await?,
                    )
                    .await?)
                        && world.is_true(&out).await?
                    {
                        return Ok(Flow::Return(out.clone()));
                    }
                    let body = {
                        let first_25 = err.clone();
                        if world.is_true(&first_25).await? {
                            first_25
                        } else {
                            out.clone()
                        }
                    };
                    return Ok(Flow::Return(if world.is_true(&body).await? {
                        {
                            let mut shown_26 = String::new();
                            shown_26.push_str("⚠ /kanban usage error\n");
                            shown_26 += &shown(world, &body, ' ', "").await?;
                            Val::from(shown_26)
                        }
                    } else {
                        text("⚠ /kanban usage error")
                    }));
                })
                .await;
            } else if takes(
                world,
                &error_22,
                &world.look_up("argparse:ArgumentError").await?,
            )
            .await?
            {
                exc = Val::from(error_22.clone());
                done_17 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_27 = String::new();
                        shown_27.push_str("⚠ /kanban usage error\n");
                        shown_27 += &shown(
                            world,
                            &world
                                .call(&usage_for_error, "__call__", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_27.push_str("\n");
                        shown_27 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_27)
                    }));
                })
                .await;
            }
        }
        match done_17? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_28 = call(
            world,
            "contextlib:redirect_stdout",
            Args::new([buf_out.clone()]),
        )
        .await?;
        enter(world, &scope_28).await?;
        let done_29 = block(async {
            let scope_30 = call(
                world,
                "contextlib:redirect_stderr",
                Args::new([buf_err.clone()]),
            )
            .await?;
            enter(world, &scope_30).await?;
            let done_31 = block(async {
                let mut done_32 = block(async {
                    call(
                        world,
                        "hermes_cli.kanban:kanban_command",
                        Args::new([args_.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_33) = &done_32 {
                    let error_33 = error_33.clone();
                    if takes(world, &error_33, &world.name("builtins:SystemExit")?).await? {
                        done_32 = block(async { Ok(Flow::Next) }).await;
                    } else if takes(world, &error_33, &world.name("builtins:Exception")?).await? {
                        exc = Val::from(error_33.clone());
                        done_32 = block(async {
                            call(
                                world,
                                "builtins:print",
                                Args::new([{
                                    let mut shown_34 = String::new();
                                    shown_34.push_str("error: ");
                                    shown_34 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_34)
                                }])
                                .with("file", world.look_up("sys:stderr").await?),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_32? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_30, done_31).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_28, done_29).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_35, part_36] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &world.call(&buf_out, "getvalue", Args::default()).await?,
                        "rstrip",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &world.call(&buf_err, "getvalue", Args::default()).await?,
                        "rstrip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        out = part_35;
        err = part_36;
        if world.is_true(&err).await? && world.is_true(&out).await? {
            return Ok({
                let mut shown_37 = String::new();
                shown_37 += &shown(world, &out, ' ', "").await?;
                shown_37.push_str("\n");
                shown_37 += &shown(world, &err, ' ', "").await?;
                Val::from(shown_37)
            });
        }
        Ok(if world.is_true(&err).await? {
            err.clone()
        } else {
            {
                let first_38 = out.clone();
                if world.is_true(&first_38).await? {
                    first_38
                } else {
                    text("(no output)")
                }
            }
        })
    })
}

/// `hermes_cli.kanban:run_slash.<locals>._usage_for_error`
fn run_slash_usage_for_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kanban_parser = locals.shared("kanban_parser");
        let subparsers = locals.shared("subparsers");
        let tokens = locals.shared("tokens");
        if world.is_true(&tokens.get()).await? {
            let mut each_1 = Each::of(world, &subparsers.get()).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let action = thing_2;
                let subparser = world
                    .call(
                        &world.get(&action, "choices").await?,
                        "get",
                        Args::new([item(world, &tokens.get(), &Val::Int(0)).await?]),
                    )
                    .await?;
                if !subparser.is_none() {
                    return world
                        .call(
                            &world
                                .call(&subparser, "format_usage", Args::default())
                                .await?,
                            "rstrip",
                            Args::default(),
                        )
                        .await;
                }
            }
        }
        world
            .call(
                &world
                    .call(&kanban_parser.get(), "format_usage", Args::default())
                    .await?,
                "rstrip",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban:_none_profile", none_profile),
    code!(
        "hermes_cli.kanban:_parse_metadata_flag",
        parse_metadata_flag
    ),
    code!("hermes_cli.kanban:_run_state_kwargs", run_state_kwargs),
    code!(
        "hermes_cli.kanban:_parse_workspace_flag",
        parse_workspace_flag
    ),
    code!("hermes_cli.kanban:_parse_branch_flag", parse_branch_flag),
    code!(
        "hermes_cli.kanban:_check_dispatcher_presence",
        check_dispatcher_presence
    ),
    code!("hermes_cli.kanban:kanban_command", kanban_command),
    code!("hermes_cli.kanban:_profile_author", profile_author),
    code!(
        "hermes_cli.kanban:_is_delegated_child_cli_mutation",
        is_delegated_child_cli_mutation
    ),
    code!("hermes_cli.kanban:_joined_words", joined_words),
    code!("hermes_cli.kanban:_stripped_or_none", stripped_or_none),
    code!("hermes_cli.kanban:_ok_or_err", ok_or_err),
    code!("hermes_cli.kanban:_bulk_ids", bulk_ids),
    code!("hermes_cli.kanban:_require_ids", require_ids),
    code!("hermes_cli.kanban:_parse_duration", parse_duration),
    code!("hermes_cli.kanban:_cmd_init", cmd_init),
    code!("hermes_cli.kanban:_cmd_heartbeat", cmd_heartbeat),
    code!("hermes_cli.kanban:_cmd_assignees", cmd_assignees),
    code!("hermes_cli.kanban:_cmd_create", cmd_create),
    code!("hermes_cli.kanban:_cmd_swarm", cmd_swarm),
    code!("hermes_cli.kanban:_cmd_list", cmd_list),
    code!("hermes_cli.kanban:_print_diagnostics", print_diagnostics),
    code!("hermes_cli.kanban:_print_section", print_section),
    code!("hermes_cli.kanban:_cmd_show", cmd_show),
    code!("hermes_cli.kanban:_cmd_assign", cmd_assign),
    code!("hermes_cli.kanban:_cmd_set_model", cmd_set_model),
    code!("hermes_cli.kanban:_cmd_reclaim", cmd_reclaim),
    code!("hermes_cli.kanban:_cmd_reassign", cmd_reassign),
    code!("hermes_cli.kanban:_rows_by_task", rows_by_task),
    code!("hermes_cli.kanban:_cmd_diagnostics", cmd_diagnostics),
    code!("hermes_cli.kanban:_cmd_link", cmd_link),
    code!("hermes_cli.kanban:_cmd_unlink", cmd_unlink),
    code!("hermes_cli.kanban:_cmd_claim", cmd_claim),
    code!("hermes_cli.kanban:_cmd_comment", cmd_comment),
    code!("hermes_cli.kanban:_cmd_attach", cmd_attach),
    code!("hermes_cli.kanban:_cmd_attachments", cmd_attachments),
    code!("hermes_cli.kanban:_cmd_attach_rm", cmd_attach_rm),
    code!("hermes_cli.kanban:_worker_run_id_for", worker_run_id_for),
    code!(
        "hermes_cli.kanban:_goal_mode_handoff_rejection",
        goal_mode_handoff_rejection
    ),
    code!("hermes_cli.kanban:_goal_gate_error", goal_gate_error),
    code!("hermes_cli.kanban:_cmd_complete", cmd_complete),
    code!("hermes_cli.kanban:_cmd_edit", cmd_edit),
    code!("hermes_cli.kanban:_commented", commented),
    code!("hermes_cli.kanban:_cmd_block", cmd_block),
    code!("hermes_cli.kanban:_cmd_schedule", cmd_schedule),
    code!("hermes_cli.kanban:_cmd_unblock", cmd_unblock),
    code!("hermes_cli.kanban:_cmd_request_review", cmd_request_review),
    code!(
        "hermes_cli.kanban:_cmd_request_changes",
        cmd_request_changes
    ),
    code!("hermes_cli.kanban:_cmd_reopen_review", cmd_reopen_review),
    code!("hermes_cli.kanban:_cmd_promote", cmd_promote),
    code!("hermes_cli.kanban:_cmd_archive", cmd_archive),
    code!("hermes_cli.kanban:_cmd_stats", cmd_stats),
    code!(
        "hermes_cli.kanban:_caller_identity_for_target",
        caller_identity_for_target
    ),
    code!(
        "hermes_cli.kanban:_cmd_notify_subscribe",
        cmd_notify_subscribe
    ),
    code!("hermes_cli.kanban:_cmd_notify_list", cmd_notify_list),
    code!(
        "hermes_cli.kanban:_cmd_notify_unsubscribe",
        cmd_notify_unsubscribe
    ),
    code!("hermes_cli.kanban:_cmd_log", cmd_log),
    code!("hermes_cli.kanban:_cmd_runs", cmd_runs),
    code!("hermes_cli.kanban:_cmd_context", cmd_context),
    code!("hermes_cli.kanban:_run_triage_sweep", run_triage_sweep),
    code!("hermes_cli.kanban:_retitled_suffix", retitled_suffix),
    code!("hermes_cli.kanban:_cmd_specify", cmd_specify),
    code!("hermes_cli.kanban:_decompose_ok_line", decompose_ok_line),
    code!("hermes_cli.kanban:_cmd_decompose", cmd_decompose),
    code!("hermes_cli.kanban:run_slash", run_slash),
];
