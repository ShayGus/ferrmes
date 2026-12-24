//! `approval.detection.shell_heredoc` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `approval.detection.shell_heredoc:_span_end`
fn span_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let cursor = locals.take("cursor");
        let closer = locals.take("closer");
        let mut end = op(world, Op::Add, &cursor, &Val::Int(1)).await?;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if equal(world, &item(world, &command, &end).await?, &closer).await? {
                return op(world, Op::Add, &end, &Val::Int(1)).await;
            }
            end = change(
                world,
                Op::Add,
                &end,
                &if (equal(world, &item(world, &command, &end).await?, &text("\\")).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &end, &Val::Int(1)).await?,
                        &call(world, "builtins:len", Args::new([command.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    Val::Int(2)
                } else {
                    Val::Int(1)
                },
            )
            .await?;
        }
        Ok(end.clone())
    })
}

/// `approval.detection.shell_heredoc:_mask_simple_quotes`
fn mask_simple_quotes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let result = list(vec![]);
        let mut cursor = Val::Int(0);
        let mut end = Val::None;
        let mut segment = Val::None;
        let mut keep = Val::None;
        while ordered(
            world,
            &cursor,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let char = item(world, &command, &cursor).await?;
            if contains(world, &text("'\""), &char).await? {
                end = if equal(world, &char, &text("'")).await? {
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &command,
                                "find",
                                Args::new([
                                    text("'"),
                                    op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                                ]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?
                } else {
                    call(
                        world,
                        "approval.detection.shell_heredoc:_span_end",
                        Args::new([command.clone(), cursor.clone(), text("\"")]),
                    )
                    .await?
                };
                segment = item(
                    world,
                    &command,
                    &slice(world, cursor.clone(), end.clone(), Val::None).await?,
                )
                .await?;
                if !(world
                    .is_true(
                        &world
                            .call(&segment, "endswith", Args::new([char.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &result,
                            "append",
                            Args::new([item(
                                world,
                                &command,
                                &slice(world, cursor.clone(), Val::None, Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?;
                    break;
                }
                keep = {
                    let first_1 = Val::Bool(equal(world, &char, &text("\"")).await?);
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            (contains(world, &segment, &text("$(")).await?)
                                || (contains(world, &segment, &text("`")).await?),
                        )
                    } else {
                        first_1
                    }
                };
                world
                    .call(
                        &result,
                        "append",
                        Args::new([if world.is_true(&keep).await? {
                            segment.clone()
                        } else {
                            op(world, Op::Mul, &char, &Val::Int(2)).await?
                        }]),
                    )
                    .await?;
                cursor = end.clone();
            } else if equal(world, &char, &text("`")).await? {
                end = call(
                    world,
                    "approval.detection.shell_heredoc:_span_end",
                    Args::new([command.clone(), cursor.clone(), text("`")]),
                )
                .await?;
                world
                    .call(
                        &result,
                        "append",
                        Args::new([item(
                            world,
                            &command,
                            &slice(world, cursor.clone(), end.clone(), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                cursor = end.clone();
            } else {
                world
                    .call(&result, "append", Args::new([char.clone()]))
                    .await?;
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            }
        }
        world
            .call(&text(""), "join", Args::new([result.clone()]))
            .await
    })
}

/// `approval.detection.shell_heredoc:_parse_heredoc_operator`
fn parse_heredoc_operator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let index = locals.take("index");
        if !(world
            .is_true(
                &world
                    .call(
                        &command,
                        "startswith",
                        Args::new([text("<<"), index.clone()]),
                    )
                    .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &command,
                            "startswith",
                            Args::new([text("<<<"), index.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let strip_tabs = world
            .call(
                &command,
                "startswith",
                Args::new([text("-"), op(world, Op::Add, &index, &Val::Int(2)).await?]),
            )
            .await?;
        let mut cursor = if world.is_true(&strip_tabs).await? {
            op(world, Op::Add, &index, &Val::Int(3)).await?
        } else {
            op(world, Op::Add, &index, &Val::Int(2)).await?
        };
        while (ordered(
            world,
            &cursor,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (contains(world, &text(" \t"), &item(world, &command, &cursor).await?).await?)
        {
            cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
        }
        if (ordered(
            world,
            &cursor,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            || (contains(world, &text("\r\n"), &item(world, &command, &cursor).await?).await?)
        {
            return Ok(Val::None);
        }
        let delimiter = list(vec![]);
        let mut quoted = Val::Bool(false);
        let mut current = Val::None;
        while (ordered(
            world,
            &cursor,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &item(world, &command, &cursor).await?,
                            "isspace",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
                || (contains(
                    world,
                    &text(";&|<>()"),
                    &item(world, &command, &cursor).await?,
                )
                .await?))
        {
            let char = item(world, &command, &cursor).await?;
            if equal(world, &char, &text("$")).await? {
                return Ok(Val::None);
            }
            if equal(world, &char, &text("\\")).await? {
                if (ordered(
                    world,
                    &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([command.clone()])).await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    || (contains(
                        world,
                        &text("\r\n"),
                        &item(
                            world,
                            &command,
                            &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Ok(Val::None);
                }
                quoted = Val::Bool(true);
                world
                    .call(
                        &delimiter,
                        "append",
                        Args::new([item(
                            world,
                            &command,
                            &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                        )
                        .await?]),
                    )
                    .await?;
                cursor = change(world, Op::Add, &cursor, &Val::Int(2)).await?;
            } else if contains(world, &text("'\""), &char).await? {
                quoted = Val::Bool(true);
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
                while (ordered(
                    world,
                    &cursor,
                    &call(world, "builtins:len", Args::new([command.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (!equal(world, &item(world, &command, &cursor).await?, &char).await?)
                {
                    current = item(world, &command, &cursor).await?;
                    if contains(world, &text("\r\n"), &current).await? {
                        return Ok(Val::None);
                    }
                    if (equal(world, &char, &text("\"")).await?)
                        && (equal(world, &current, &text("\\")).await?)
                    {
                        if ordered(
                            world,
                            &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                            &call(world, "builtins:len", Args::new([command.clone()])).await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?
                        {
                            return Ok(Val::None);
                        }
                        if contains(
                            world,
                            &text("$`\"\\\n"),
                            &item(
                                world,
                                &command,
                                &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                            )
                            .await?,
                        )
                        .await?
                        {
                            cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
                            current = item(world, &command, &cursor).await?;
                        }
                    }
                    world
                        .call(&delimiter, "append", Args::new([current.clone()]))
                        .await?;
                    cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
                }
                if ordered(
                    world,
                    &cursor,
                    &call(world, "builtins:len", Args::new([command.clone()])).await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    return Ok(Val::None);
                }
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            } else {
                world
                    .call(&delimiter, "append", Args::new([char.clone()]))
                    .await?;
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            }
        }
        if !world.is_true(&delimiter).await? && !world.is_true(&quoted).await? {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            cursor.clone(),
            world
                .call(&text(""), "join", Args::new([delimiter.clone()]))
                .await?,
            strip_tabs.clone(),
            quoted.clone(),
        ]))
    })
}

/// `approval.detection.shell_heredoc:_is_fd_redirect_ampersand`
fn is_fd_redirect_ampersand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let index = locals.take("index");
        let before = if world.is_true(&index).await? {
            item(
                world,
                &command,
                &op(world, Op::Sub, &index, &Val::Int(1)).await?,
            )
            .await?
        } else {
            text("")
        };
        let after = if ordered(
            world,
            &op(world, Op::Add, &index, &Val::Int(1)).await?,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            item(
                world,
                &command,
                &op(world, Op::Add, &index, &Val::Int(1)).await?,
            )
            .await?
        } else {
            text("")
        };
        Ok(Val::Bool(
            (contains(world, &text("<>"), &before).await?)
                || (equal(world, &after, &text(">")).await?),
        ))
    })
}

/// `approval.detection.shell_heredoc:_scan_heredoc_command_unit`
fn scan_heredoc_command_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let start = locals.take("start");
        let mut cursor = start.clone();
        let mut quote = Val::None;
        let mut comment = Val::Bool(false);
        let specs = list(vec![]);
        let mut unknown_operator = Val::Bool(false);
        let operators = list(vec![]);
        let mut owner_start = start.clone();
        let mut parsed = Val::None;
        let mut opener_index = Val::None;
        let mut delimiter = Val::None;
        let mut strip_tabs = Val::None;
        let mut quoted = Val::None;
        let mut pair = Val::None;
        let mut operator = Val::None;
        while ordered(
            world,
            &cursor,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let char = item(world, &command, &cursor).await?;
            if (equal(world, &char, &text("\n")).await?)
                && (world.is_true(&comment).await? || quote.is_none())
            {
                break;
            }
            let escaped = Val::Bool(
                (equal(world, &char, &text("\\")).await?)
                    && (!equal(world, &quote, &text("'")).await?)
                    && !world.is_true(&comment).await?
                    && (ordered(
                        world,
                        &op(world, Op::Add, &cursor, &Val::Int(1)).await?,
                        &call(world, "builtins:len", Args::new([command.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?),
            );
            if world.is_true(&comment).await? || !quote.is_none() || world.is_true(&escaped).await?
            {
                if equal(world, &char, &quote).await? {
                    quote = Val::None;
                }
                cursor = change(
                    world,
                    Op::Add,
                    &cursor,
                    &if world.is_true(&escaped).await? {
                        Val::Int(2)
                    } else {
                        Val::Int(1)
                    },
                )
                .await?;
            } else if contains(world, &text("'\"`"), &char).await? {
                quote = char.clone();
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            } else if (equal(world, &char, &text("#")).await?)
                && ((equal(world, &cursor, &start).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &command,
                                        &op(world, Op::Sub, &cursor, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "isspace",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                    || (contains(
                        world,
                        &text(";&|()"),
                        &item(
                            world,
                            &command,
                            &op(world, Op::Sub, &cursor, &Val::Int(1)).await?,
                        )
                        .await?,
                    )
                    .await?))
            {
                comment = Val::Bool(true);
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            } else if world
                .is_true(
                    &world
                        .call(
                            &command,
                            "startswith",
                            Args::new([text("<<<"), cursor.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                cursor = change(world, Op::Add, &cursor, &Val::Int(3)).await?;
            } else if world
                .is_true(
                    &world
                        .call(
                            &command,
                            "startswith",
                            Args::new([text("<<"), cursor.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                parsed = call(
                    world,
                    "approval.detection.shell_heredoc:_parse_heredoc_operator",
                    Args::new([command.clone(), cursor.clone()]),
                )
                .await?;
                if parsed.is_none() {
                    unknown_operator = Val::Bool(true);
                    cursor = change(world, Op::Add, &cursor, &Val::Int(2)).await?;
                } else {
                    opener_index = cursor.clone();
                    let [part_1, part_2, part_3, part_4] = unpack(world, &parsed).await?;
                    cursor = part_1;
                    delimiter = part_2;
                    strip_tabs = part_3;
                    quoted = part_4;
                    world
                        .call(
                            &specs,
                            "append",
                            Args::new([Val::tuple([
                                delimiter.clone(),
                                strip_tabs.clone(),
                                quoted.clone(),
                                opener_index.clone(),
                            ])]),
                        )
                        .await?;
                }
            } else if (contains(world, &text(";|&"), &char).await?)
                && !((equal(world, &char, &text("&")).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "approval.detection.shell_heredoc:_is_fd_redirect_ampersand",
                                Args::new([command.clone(), cursor.clone()]),
                            )
                            .await?,
                        )
                        .await?)
            {
                pair = item(
                    world,
                    &command,
                    &slice(
                        world,
                        cursor.clone(),
                        op(world, Op::Add, &cursor, &Val::Int(2)).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                operator = if contains(
                    world,
                    &Val::tuple([text("||"), text("|&"), text("&&")]),
                    &pair,
                )
                .await?
                {
                    pair.clone()
                } else {
                    char.clone()
                };
                world
                    .call(
                        &operators,
                        "append",
                        Args::new([Val::tuple([cursor.clone(), operator.clone()])]),
                    )
                    .await?;
                cursor = change(
                    world,
                    Op::Add,
                    &cursor,
                    &call(world, "builtins:len", Args::new([operator.clone()])).await?,
                )
                .await?;
                if !world.is_true(&specs).await? {
                    owner_start = cursor.clone();
                }
            } else {
                cursor = change(world, Op::Add, &cursor, &Val::Int(1)).await?;
            }
        }
        Ok(Val::tuple([
            cursor.clone(),
            specs.clone(),
            unknown_operator.clone(),
            operators.clone(),
            owner_start.clone(),
        ]))
    })
}

/// `approval.detection.shell_heredoc:_heredoc_feeds_only_inert_owner`
fn heredoc_feeds_only_inert_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let start = locals.take("start");
        let end = locals.take("end");
        let first_opener = locals.take("first_opener");
        let operators = locals.take("operators");
        let consumer_re = locals.take("consumer_re");
        let before = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &operators).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let op_ = part_5;
                if !(ordered(world, &i, &first_opener, std::cmp::Ordering::is_lt).await?) {
                    continue;
                }
                all_1.push(
                    op(
                        world,
                        Op::Add,
                        &i,
                        &call(world, "builtins:len", Args::new([op_.clone()])).await?,
                    )
                    .await?,
                );
            }
            all_1
        });
        let after = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &operators).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let i = part_9;
                let op_ = part_10;
                if !(ordered(world, &i, &first_opener, std::cmp::Ordering::is_gt).await?) {
                    continue;
                }
                all_6.push(Val::tuple([i.clone(), op_.clone()]));
            }
            all_6
        });
        if {
            let mut found_11 = false;
            let mut each_13 = Each::of(world, &after).await?;
            'search_12: while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16] = unpack(world, &thing_14).await?;
                let _i = part_15;
                let op_ = part_16;
                if !contains(world, &Val::tuple([text("|"), text("|&")]), &op_).await? {
                    found_11 = true;
                    break 'search_12;
                }
            }
            found_11
        } {
            return Ok(Val::Bool(false));
        }
        let bounds = op(
            world,
            Op::Add,
            &list({
                let mut all_17 = Vec::new();
                let mut each_18 = Each::of(world, &after).await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    let [part_20, part_21] = unpack(world, &thing_19).await?;
                    let i = part_20;
                    let _op_ = part_21;
                    all_17.push(i.clone());
                }
                all_17
            }),
            &list(vec![end.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &consumer_re,
                        "search",
                        Args::new([call(
                            world,
                            "approval.detection.shell_heredoc:_mask_simple_quotes",
                            Args::new([item(
                                world,
                                &command,
                                &slice(
                                    world,
                                    if world.is_true(&before).await? {
                                        item(world, &before, &Val::Int(-1)).await?
                                    } else {
                                        start.clone()
                                    },
                                    item(world, &bounds, &Val::Int(0)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_22 = true;
            let mut each_24 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([after.clone()])).await?,
            )
            .await?;
            'search_23: while let Some(thing_25) = each_24.next(world).await? {
                let [part_26, part_27] = unpack(world, &thing_25).await?;
                let k = part_26;
                let [part_28, part_29] = unpack(world, &part_27).await?;
                let i = part_28;
                let op_ = part_29;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("approval.detection.shell_heredoc:_PIPE_FILTER_RE")
                                    .await?,
                                "search",
                                Args::new([call(
                                    world,
                                    "approval.detection.shell_heredoc:_mask_simple_quotes",
                                    Args::new([item(
                                        world,
                                        &command,
                                        &slice(
                                            world,
                                            op(
                                                world,
                                                Op::Add,
                                                &i,
                                                &call(
                                                    world,
                                                    "builtins:len",
                                                    Args::new([op_.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?,
                                            item(
                                                world,
                                                &bounds,
                                                &op(world, Op::Add, &k, &Val::Int(1)).await?,
                                            )
                                            .await?,
                                            Val::None,
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_22 = false;
                    break 'search_23;
                }
            }
            found_22
        }))
    })
}

/// `approval.detection.shell_heredoc:_find_heredoc_close`
fn find_heredoc_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let body_start = locals.take("body_start");
        let delimiter = locals.take("delimiter");
        let strip_tabs = locals.take("strip_tabs");
        let joins_continuations = locals.take("joins_continuations");
        let [part_1, part_2] = unpack(world, &Val::tuple([body_start.clone(), text("")])).await?;
        let mut cursor = part_1;
        let mut line = part_2;
        loop {
            let newline = world
                .call(&command, "find", Args::new([text("\n"), cursor.clone()]))
                .await?;
            let after = if equal(world, &newline, &Val::Int(-1)).await? {
                call(world, "builtins:len", Args::new([command.clone()])).await?
            } else {
                op(world, Op::Add, &newline, &Val::Int(1)).await?
            };
            line = change(
                world,
                Op::Add,
                &line,
                &world
                    .call(
                        &world
                            .call(
                                &item(
                                    world,
                                    &command,
                                    &slice(world, cursor.clone(), after.clone(), Val::None).await?,
                                )
                                .await?,
                                "removesuffix",
                                Args::new([text("\n")]),
                            )
                            .await?,
                        "removesuffix",
                        Args::new([text("\r")]),
                    )
                    .await?,
            )
            .await?;
            cursor = after.clone();
            if world.is_true(&joins_continuations).await?
                && (!equal(world, &newline, &Val::Int(-1)).await?)
                && world
                    .is_true(
                        &op(
                            world,
                            Op::Mod,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([line.clone()])).await?,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([world
                                        .call(&line, "rstrip", Args::new([text("\\")]))
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?,
                            &Val::Int(2),
                        )
                        .await?,
                    )
                    .await?
            {
                line = item(
                    world,
                    &line,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?;
                continue;
            }
            let candidate = if world.is_true(&strip_tabs).await? {
                world.call(&line, "lstrip", Args::new([text("\t")])).await?
            } else {
                line.clone()
            };
            if equal(world, &candidate, &delimiter).await? {
                return Ok(after.clone());
            }
            if equal(world, &newline, &Val::Int(-1)).await? {
                return Ok(Val::None);
            }
            line = text("");
        }
    })
}

/// `approval.detection.shell_heredoc:iter_heredoc_bodies`
fn iter_heredoc_bodies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        if !contains(world, &command, &text("<<")).await? {
            return Ok(Val::None);
        }
        let mut command_start = Val::Int(0);
        let mut delimiter = Val::None;
        let mut strip_tabs = Val::None;
        let mut _quoted = Val::None;
        let mut _opener = Val::None;
        let mut close_end = Val::None;
        let mut terminator_start = Val::None;
        while ordered(
            world,
            &command_start,
            &call(world, "builtins:len", Args::new([command.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let [part_1, part_2, part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "approval.detection.shell_heredoc:_scan_heredoc_command_unit",
                    Args::new([command.clone(), command_start.clone()]),
                )
                .await?,
            )
            .await?;
            let command_end = part_1;
            let specs = part_2;
            let unknown_operator = part_3;
            let _post = part_4;
            let owner_start = part_5;
            if world.is_true(&unknown_operator).await? {
                return Ok(Val::None);
            }
            if !world.is_true(&specs).await? {
                command_start = op(world, Op::Add, &command_end, &Val::Int(1)).await?;
                continue;
            }
            let mut body_cursor = op(world, Op::Add, &command_end, &Val::Int(1)).await?;
            let bodies = list(vec![]);
            let mut each_6 = Each::of(world, &specs).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9, part_10, part_11] = unpack(world, &thing_7).await?;
                delimiter = part_8;
                strip_tabs = part_9;
                _quoted = part_10;
                _opener = part_11;
                close_end = call(
                    world,
                    "approval.detection.shell_heredoc:_find_heredoc_close",
                    Args::new([
                        command.clone(),
                        body_cursor.clone(),
                        delimiter.clone(),
                        strip_tabs.clone(),
                    ]),
                )
                .await?;
                if close_end.is_none() {
                    return Ok(Val::None);
                }
                terminator_start = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &command,
                            "rfind",
                            Args::new([
                                text("\n"),
                                body_cursor.clone(),
                                op(world, Op::Sub, &close_end, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                world
                    .call(
                        &bodies,
                        "append",
                        Args::new([item(
                            world,
                            &command,
                            &slice(
                                world,
                                body_cursor.clone(),
                                call(
                                    world,
                                    "builtins:max",
                                    Args::new([body_cursor.clone(), terminator_start.clone()]),
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                body_cursor = close_end.clone();
            }
            locals
                .give(Val::tuple([
                    item(
                        world,
                        &command,
                        &slice(world, owner_start.clone(), command_end.clone(), Val::None).await?,
                    )
                    .await?,
                    world
                        .call(&text(""), "join", Args::new([bodies.clone()]))
                        .await?,
                ]))
                .await?;
            command_start = body_cursor.clone();
        }
        Ok(Val::None)
    })
}

/// `approval.detection.shell_heredoc:_inert_heredoc_body_ranges`
fn inert_heredoc_body_ranges(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let consumer_re = locals.take("consumer_re");
        if !contains(world, &command, &text("<<")).await? {
            return Ok(list(vec![]));
        }
        let last_opener_index = world
            .call(&command, "rfind", Args::new([text("<<")]))
            .await?;
        let ranges = list(vec![]);
        let mut command_start = Val::Int(0);
        let mut delimiter = Val::None;
        let mut strip_tabs = Val::None;
        let mut _quoted = Val::None;
        let mut opener_index = Val::None;
        let mut close_end = Val::None;
        while ordered(
            world,
            &command_start,
            &last_opener_index,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let [part_1, part_2, part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "approval.detection.shell_heredoc:_scan_heredoc_command_unit",
                    Args::new([command.clone(), command_start.clone()]),
                )
                .await?,
            )
            .await?;
            let command_end = part_1;
            let specs = part_2;
            let unknown_operator = part_3;
            let operators = part_4;
            let _owner_start = part_5;
            if world.is_true(&unknown_operator).await? {
                return Ok(list(vec![]));
            }
            if !world.is_true(&specs).await? {
                if ordered(
                    world,
                    &command_end,
                    &call(world, "builtins:len", Args::new([command.clone()])).await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    break;
                }
                command_start = op(world, Op::Add, &command_end, &Val::Int(1)).await?;
                continue;
            }
            if ordered(
                world,
                &command_end,
                &call(world, "builtins:len", Args::new([command.clone()])).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(list(vec![]));
            }
            let mut body_cursor = op(world, Op::Add, &command_end, &Val::Int(1)).await?;
            let body_ranges = list(vec![]);
            let mut each_6 = Each::of(world, &specs).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9, part_10, part_11] = unpack(world, &thing_7).await?;
                delimiter = part_8;
                strip_tabs = part_9;
                _quoted = part_10;
                opener_index = part_11;
                close_end = call(
                    world,
                    "approval.detection.shell_heredoc:_find_heredoc_close",
                    Args::new([
                        command.clone(),
                        body_cursor.clone(),
                        delimiter.clone(),
                        strip_tabs.clone(),
                    ]),
                )
                .await?;
                if close_end.is_none() {
                    return Ok(list(vec![]));
                }
                world
                    .call(
                        &body_ranges,
                        "append",
                        Args::new([Val::tuple([
                            body_cursor.clone(),
                            close_end.clone(),
                            opener_index.clone(),
                        ])]),
                    )
                    .await?;
                body_cursor = close_end.clone();
            }
            let masked_opener = call(
                world,
                "approval.detection.shell_heredoc:_mask_simple_quotes",
                Args::new([item(
                    world,
                    &command,
                    &slice(world, command_start.clone(), command_end.clone(), Val::None).await?,
                )
                .await?]),
            )
            .await?;
            if {
                let mut found_18 = true;
                let mut each_20 = Each::of(world, &specs).await?;
                'search_19: while let Some(thing_21) = each_20.next(world).await? {
                    let [part_22, part_23, part_24, part_25] = unpack(world, &thing_21).await?;
                    let _delimiter_2 = part_22;
                    let _strip_tabs_2 = part_23;
                    let quoted = part_24;
                    let _opener = part_25;
                    if !world.is_true(&quoted).await? {
                        found_18 = false;
                        break 'search_19;
                    }
                }
                found_18
            } && !({
                let mut found_26 = false;
                let mut each_28 = Each::of(
                    world,
                    &Val::tuple([
                        text("$("),
                        text("`"),
                        text("<("),
                        text(">("),
                        text("("),
                        text(")"),
                        text("{"),
                        text("}"),
                    ]),
                )
                .await?;
                'search_27: while let Some(thing_29) = each_28.next(world).await? {
                    let marker = thing_29;
                    if contains(world, &masked_opener, &marker).await? {
                        found_26 = true;
                        break 'search_27;
                    }
                }
                found_26
            }) {
                if world
                    .is_true(
                        &call(
                            world,
                            "approval.detection.shell_heredoc:_heredoc_feeds_only_inert_owner",
                            Args::new([
                                command.clone(),
                                command_start.clone(),
                                command_end.clone(),
                                item(
                                    world,
                                    &item(world, &specs, &Val::Int(0)).await?,
                                    &Val::Int(3),
                                )
                                .await?,
                                operators.clone(),
                                consumer_re.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &ranges,
                            "extend",
                            Args::new([list({
                                let mut all_12 = Vec::new();
                                let mut each_13 = Each::of(world, &body_ranges).await?;
                                while let Some(thing_14) = each_13.next(world).await? {
                                    let [part_15, part_16, part_17] =
                                        unpack(world, &thing_14).await?;
                                    let body_start = part_15;
                                    let body_end = part_16;
                                    let _opener = part_17;
                                    all_12.push(Val::tuple([body_start.clone(), body_end.clone()]));
                                }
                                all_12
                            })]),
                        )
                        .await?;
                }
            }
            command_start = body_cursor.clone();
        }
        Ok(ranges.clone())
    })
}

/// `approval.detection.shell_heredoc:_replace_ranges`
fn replace_ranges(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let ranges = locals.take("ranges");
        let keep_newlines = locals.take("keep_newlines");
        let mut parts = list(vec![]);
        let mut previous = Val::Int(0);
        let mut each_1 = Each::of(world, &ranges).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let start = part_3;
            let end = part_4;
            parts = change(
                world,
                Op::Add,
                &parts,
                &list(vec![
                    item(
                        world,
                        &command,
                        &slice(world, previous.clone(), start.clone(), Val::None).await?,
                    )
                    .await?,
                    if world.is_true(&keep_newlines).await? {
                        op(
                            world,
                            Op::Mul,
                            &text("\n"),
                            &world
                                .call(
                                    &command,
                                    "count",
                                    Args::new([text("\n"), start.clone(), end.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    } else {
                        text("")
                    },
                ]),
            )
            .await?;
            previous = end.clone();
        }
        op(
            world,
            Op::Add,
            &world
                .call(&text(""), "join", Args::new([parts.clone()]))
                .await?,
            &item(
                world,
                &command,
                &slice(world, previous.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await
    })
}

/// `approval.detection.shell_heredoc:strip_inert_heredoc_bodies`
fn strip_inert_heredoc_bodies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mask_code_consumers = locals.take("mask_code_consumers");
        let consumer_re = if world.is_true(&mask_code_consumers).await? {
            world
                .look_up("approval.detection.shell_heredoc:_INERT_HEREDOC_CONSUMER_RE")
                .await?
        } else {
            world
                .look_up("approval.detection.shell_heredoc:_STRICT_INERT_HEREDOC_CONSUMER_RE")
                .await?
        };
        call(
            world,
            "approval.detection.shell_heredoc:_replace_ranges",
            Args::new([
                command.clone(),
                call(
                    world,
                    "approval.detection.shell_heredoc:_inert_heredoc_body_ranges",
                    Args::new([command.clone(), consumer_re.clone()]),
                )
                .await?,
            ])
            .with("keep_newlines", Val::Bool(true)),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("approval.detection.shell_heredoc:_span_end", span_end),
    code!(
        "approval.detection.shell_heredoc:_mask_simple_quotes",
        mask_simple_quotes
    ),
    code!(
        "approval.detection.shell_heredoc:_parse_heredoc_operator",
        parse_heredoc_operator
    ),
    code!(
        "approval.detection.shell_heredoc:_is_fd_redirect_ampersand",
        is_fd_redirect_ampersand
    ),
    code!(
        "approval.detection.shell_heredoc:_scan_heredoc_command_unit",
        scan_heredoc_command_unit
    ),
    code!(
        "approval.detection.shell_heredoc:_heredoc_feeds_only_inert_owner",
        heredoc_feeds_only_inert_owner
    ),
    code!(
        "approval.detection.shell_heredoc:_find_heredoc_close",
        find_heredoc_close
    ),
    code!(
        "approval.detection.shell_heredoc:iter_heredoc_bodies",
        iter_heredoc_bodies
    ),
    code!(
        "approval.detection.shell_heredoc:_inert_heredoc_body_ranges",
        inert_heredoc_body_ranges
    ),
    code!(
        "approval.detection.shell_heredoc:_replace_ranges",
        replace_ranges
    ),
    code!(
        "approval.detection.shell_heredoc:strip_inert_heredoc_bodies",
        strip_inert_heredoc_bodies
    ),
];
