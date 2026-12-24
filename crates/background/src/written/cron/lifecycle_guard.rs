//! `cron.lifecycle_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.lifecycle_guard:_is_interpreter_image`
fn is_interpreter_image(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let substring = locals.take("substring");
        let name = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world.call(&value, "strip", Args::default()).await?,
                                "strip",
                                Args::new([text("\"'")]),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "removesuffix",
                Args::new([text(".exe")]),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&name, "endswith", Args::new([text("*")]))
                    .await?,
            )
            .await?
        {
            let prefix = world.call(&name, "rstrip", Args::new([text("*")])).await?;
            return Ok({
                let first_1 = world
                    .call(&text("python"), "startswith", Args::new([prefix.clone()]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(
                            &world
                                .look_up("cron.lifecycle_guard:_HOST_INTERPRETER_NAME")
                                .await?,
                            "startswith",
                            Args::new([prefix.clone()]),
                        )
                        .await?
                }
            });
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_INTERPRETER_IMAGE_RE")
                            .await?,
                        "match",
                        Args::new([name.clone()]),
                    )
                    .await?,
            )
            .await?
            || (equal(
                world,
                &name,
                &world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_HOST_INTERPRETER_NAME")
                            .await?,
                        "removesuffix",
                        Args::new([text(".exe")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_3 = substring.clone();
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        ordered(
                            world,
                            &call(world, "builtins:len", Args::new([name.clone()])).await?,
                            &Val::Int(2),
                            std::cmp::Ordering::is_ge,
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        world
                            .call(&text("python"), "startswith", Args::new([name.clone()]))
                            .await?
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `cron.lifecycle_guard:_pattern_reaches_host_interpreter`
fn pattern_reaches_host_interpreter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pattern = locals.take("pattern");
        let full_cmdline = locals.take("full_cmdline");
        let exact = locals.take("exact");
        let mut core = world
            .call(
                &world
                    .call(
                        &world.call(&pattern, "strip", Args::default()).await?,
                        "strip",
                        Args::new([text("\"'")]),
                    )
                    .await?,
                "lstrip",
                Args::new([text("^")]),
            )
            .await?;
        core = world
            .call(&core, "removesuffix", Args::new([text("$")]))
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &if world.is_true(&full_cmdline).await? {
                world
                    .call(&core, "partition", Args::new([text(" ")]))
                    .await?
            } else {
                Val::tuple([core.clone(), text(""), text("")])
            },
        )
        .await?;
        let mut head = part_1;
        let _unused = part_2;
        let mut rest = part_3;
        let match_ = if world
            .is_true(
                &call(
                    world,
                    "cron.lifecycle_guard:_is_interpreter_image",
                    Args::new([head.clone()])
                        .with("substring", Val::Bool(!world.is_true(&exact).await?)),
                )
                .await?,
            )
            .await?
        {
            Val::None
        } else {
            world
                .call(
                    &world.look_up("cron.lifecycle_guard:_ERE_TAIL").await?,
                    "search",
                    Args::new([head.clone()]),
                )
                .await?
        };
        if world.is_true(&match_).await? {
            rest = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &head,
                        &slice(
                            world,
                            world.call(&match_, "start", Args::default()).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text(" "),
                )
                .await?,
                &rest,
            )
            .await?;
            head = item(
                world,
                &head,
                &slice(
                    world,
                    Val::None,
                    world.call(&match_, "start", Args::default()).await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.lifecycle_guard:_is_interpreter_image",
                    Args::new([head.clone()])
                        .with("substring", Val::Bool(!world.is_true(&exact).await?)),
                )
                .await?,
            )
            .await?)
        {
            return Ok({
                let first_4 = full_cmdline.clone();
                if world.is_true(&first_4).await? {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_GATEWAY_CMDLINE_TOKEN_RE")
                                    .await?,
                                "search",
                                Args::new([core.clone()]),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    first_4
                }
            });
        }
        Ok({
            let first_6 = Val::Bool(
                !(world
                    .is_true(&world.call(&rest, "strip", Args::default()).await?)
                    .await?),
            );
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_5 = call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_ERE_WILDCARD_ONLY")
                                    .await?,
                                "match",
                                Args::new([rest.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::Bool(
                            contains(
                                world,
                                &world.call(&rest, "lower", Args::default()).await?,
                                &text("hermes"),
                            )
                            .await?,
                        )
                    }
                }
            }
        })
    })
}

/// `cron.lifecycle_guard:_killer_targets_host_interpreter`
fn killer_targets_host_interpreter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let args_ = locals.take("args");
        let mut position = Val::None;
        let mut token = Val::None;
        if contains(
            world,
            &Val::tuple([text("pkill"), text("pgrep"), text("killall"), text("pidof")]),
            &name,
        )
        .await?
        {
            let exact = Val::Bool(
                (equal(world, &name, &text("pidof")).await?)
                    || (!equal(
                        world,
                        &Val::Bool(equal(world, &name, &text("killall")).await?),
                        &Val::Bool({
                            let mut found_1 = false;
                            let mut each_3 = Each::of(world, &args_).await?;
                            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                                let t = thing_4;
                                if contains(
                                    world,
                                    &Val::tuple([
                                        text("-r"),
                                        text("--regexp"),
                                        text("-x"),
                                        text("--exact"),
                                    ]),
                                    &t,
                                )
                                .await?
                                {
                                    found_1 = true;
                                    break 'search_2;
                                }
                            }
                            found_1
                        }),
                    )
                    .await?),
            );
            let full_cmdline = {
                let first_9 = Val::Bool(
                    contains(world, &Val::tuple([text("pkill"), text("pgrep")]), &name).await?,
                );
                if world.is_true(&first_9).await? {
                    Val::Bool({
                        let mut found_5 = false;
                        let mut each_7 = Each::of(world, &args_).await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let t = thing_8;
                            if contains(world, &Val::tuple([text("-f"), text("--full")]), &t)
                                .await?
                            {
                                found_5 = true;
                                break 'search_6;
                            }
                        }
                        found_5
                    })
                } else {
                    first_9
                }
            };
            let mut operands = list(vec![]);
            position = Val::Int(0);
            while ordered(
                world,
                &position,
                &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                token = item(world, &args_, &position).await?;
                if equal(world, &token, &text("--")).await? {
                    operands = change(
                        world,
                        Op::Add,
                        &operands,
                        &item(
                            world,
                            &args_,
                            &slice(
                                world,
                                op(world, Op::Add, &position, &Val::Int(1)).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                    break;
                }
                if contains(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("cron.lifecycle_guard:_KILLER_VALUE_OPTIONS")
                            .await?,
                        &name,
                    )
                    .await?,
                    &token,
                )
                .await?
                {
                    position = change(world, Op::Add, &position, &Val::Int(2)).await?;
                    continue;
                }
                if !(world
                    .is_true(
                        &world
                            .call(&token, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(&operands, "append", Args::new([token.clone()]))
                        .await?;
                }
                position = change(world, Op::Add, &position, &Val::Int(1)).await?;
            }
            return Ok(Val::Bool({
                let mut found_10 = false;
                let mut each_12 = Each::of(world, &operands).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let op_ = thing_13;
                    if world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_pattern_reaches_host_interpreter",
                                Args::new([op_.clone()])
                                    .with("full_cmdline", full_cmdline.clone())
                                    .with("exact", exact.clone()),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_10 = true;
                        break 'search_11;
                    }
                }
                found_10
            }));
        }
        let mut option = Val::None;
        if equal(world, &name, &text("taskkill")).await? {
            let mut filter_match = Val::None;
            let mut each_14 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([item(
                        world,
                        &args_,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_15).await?;
                position = part_16;
                token = part_17;
                option = world
                    .call(
                        &world.call(&token, "lower", Args::default()).await?,
                        "lstrip",
                        Args::new([text("/-")]),
                    )
                    .await?;
                let value = item(
                    world,
                    &args_,
                    &op(world, Op::Add, &position, &Val::Int(1)).await?,
                )
                .await?;
                if (equal(world, &option, &text("im")).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_is_interpreter_image",
                                Args::new([value.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Ok(Val::Bool(true));
                }
                if equal(world, &option, &text("fi")).await? {
                    filter_match = call(
                        world,
                        "re:match",
                        Args::new([
                            text("(?i)\\s*['\\\"]?imagename\\s+eq\\s+(\\S+)"),
                            value.clone(),
                        ]),
                    )
                    .await?;
                    if world.is_true(&filter_match).await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "cron.lifecycle_guard:_is_interpreter_image",
                                    Args::new([world
                                        .call(&filter_match, "group", Args::new([Val::Int(1)]))
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        return Ok(Val::Bool(true));
                    }
                }
            }
            return Ok(Val::Bool(false));
        }
        let values = list(vec![]);
        let mut each_18 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([args_.clone()])).await?,
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21] = unpack(world, &thing_19).await?;
            position = part_20;
            token = part_21;
            let [part_22, part_23, part_24] = unpack(
                world,
                &world
                    .call(&token, "partition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            option = part_22;
            let _unused = part_23;
            let inline_value = part_24;
            if contains(
                world,
                &Val::tuple([text("-name"), text("-processname"), text("-n")]),
                &world.call(&option, "lower", Args::default()).await?,
            )
            .await?
            {
                world
                    .call(
                        &values,
                        "append",
                        Args::new([if world.is_true(&inline_value).await? {
                            inline_value.clone()
                        } else {
                            if ordered(
                                world,
                                &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?
                            {
                                item(
                                    world,
                                    &args_,
                                    &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                )
                                .await?
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
            } else if (equal(world, &name, &text("get-process")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(&token, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?)
                && ((equal(world, &position, &Val::Int(0)).await?)
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &args_,
                                        &op(world, Op::Sub, &position, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "startswith",
                                    Args::new([text("-")]),
                                )
                                .await?,
                        )
                        .await?))
            {
                world
                    .call(&values, "append", Args::new([token.clone()]))
                    .await?;
            }
        }
        Ok(Val::Bool({
            let mut found_25 = false;
            let mut each_27 = Each::of(world, &values).await?;
            'search_26: while let Some(thing_28) = each_27.next(world).await? {
                let value_2 = thing_28;
                let mut each_29 = Each::of(
                    world,
                    &world
                        .call(&value_2, "split", Args::new([text(",")]))
                        .await?,
                )
                .await?;
                while let Some(thing_30) = each_29.next(world).await? {
                    let part = thing_30;
                    if world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_is_interpreter_image",
                                Args::new([part.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_25 = true;
                        break 'search_26;
                    }
                }
            }
            found_25
        }))
    })
}

/// `cron.lifecycle_guard:_segment_names_host_interpreter`
fn segment_names_host_interpreter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let killers = locals.take("killers");
        let index = call(
            world,
            "cron.lifecycle_guard:_executed_command_index",
            Args::new([tokens.clone()]),
        )
        .await?;
        let mut candidates = if !index.is_none() {
            list(vec![index.clone()])
        } else {
            list(vec![])
        };
        candidates = change(
            world,
            Op::Add,
            &candidates,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([tokens.clone()])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let i = part_4;
                    let token = part_5;
                    if !(contains(
                        world,
                        &killers,
                        &world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "cron.lifecycle_guard:_executable_name",
                                            Args::new([token.clone()]),
                                        )
                                        .await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                "removesuffix",
                                Args::new([text(".exe")]),
                            )
                            .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(i.clone());
                }
                all_1
            }),
        )
        .await?;
        let mut each_6 = Each::of(world, &candidates).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let position = thing_7;
            let name = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "cron.lifecycle_guard:_executable_name",
                                Args::new([item(world, &tokens, &position).await?]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "removesuffix",
                    Args::new([text(".exe")]),
                )
                .await?;
            if (contains(world, &killers, &name).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_killer_targets_host_interpreter",
                            Args::new([
                                name.clone(),
                                item(
                                    world,
                                    &tokens,
                                    &slice(
                                        world,
                                        op(world, Op::Add, &position, &Val::Int(1)).await?,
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
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:contains_host_interpreter_kill`
fn contains_host_interpreter_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let normalized = world
            .call(
                &world
                    .look_up("cron.lifecycle_guard:_SHELL_LINE_CONTINUATION")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        let kill_verb_present = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world.look_up("cron.lifecycle_guard:_KILL_VERB_RE").await?,
                    "search",
                    Args::new([normalized.clone()]),
                )
                .await?]),
        )
        .await?;
        let mut tokens = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([normalized.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            let joined = world
                .call(&text(" "), "join", Args::new([segment.clone()]))
                .await?;
            let stripped = world
                .call(
                    &world
                        .look_up("cron.lifecycle_guard:_ARGV_LIST_PUNCTUATION")
                        .await?,
                    "sub",
                    Args::new([text(" "), joined.clone()]),
                )
                .await?;
            let mut each_3 = Each::of(
                world,
                &if !equal(world, &stripped, &joined).await? {
                    list(vec![
                        segment.clone(),
                        world.call(&stripped, "split", Args::default()).await?,
                    ])
                } else {
                    list(vec![segment.clone()])
                },
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                tokens = thing_4;
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_segment_names_host_interpreter",
                            Args::new([
                                tokens.clone(),
                                world.look_up("cron.lifecycle_guard:_NAME_KILLERS").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
                if world.is_true(&kill_verb_present).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_segment_names_host_interpreter",
                                Args::new([
                                    tokens.clone(),
                                    world
                                        .look_up("cron.lifecycle_guard:_NAME_ENUMERATORS")
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:_current_profile_name`
fn current_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_profile_name = world
            .look_up("hermes_cli.profiles:current_profile_name")
            .await?;
        world
            .call(&current_profile_name, "__call__", Args::default())
            .await
    })
}

/// `cron.lifecycle_guard:_named_profile_is_current`
fn named_profile_is_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let named = locals.take("named");
        let current = call(
            world,
            "cron.lifecycle_guard:_current_profile_name",
            Args::default(),
        )
        .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([current.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &world.call(&named, "strip", Args::default()).await?,
                                "casefold",
                                Args::default(),
                            )
                            .await?,
                        &world
                            .call(
                                &world.call(&current, "strip", Args::default()).await?,
                                "casefold",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `cron.lifecycle_guard:_contains_launchctl_gateway_lifecycle`
fn contains_launchctl_gateway_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized_text = locals.take("normalized_text");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_LAUNCHCTL_LIFECYCLE_VERBS_RE")
                            .await?,
                        "search",
                        Args::new([normalized_text.clone()]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("cron.lifecycle_guard:_HERMES_GATEWAY_LABEL_RE")
                                .await?,
                            "search",
                            Args::new([normalized_text.clone()]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `cron.lifecycle_guard:contains_gateway_lifecycle_command`
fn contains_gateway_lifecycle_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(Val::Bool(false));
        }
        let strip_inert_heredoc_bodies = world
            .look_up("approval.detection.shell_heredoc:strip_inert_heredoc_bodies")
            .await?;
        text_ = world
            .call(
                &strip_inert_heredoc_bodies,
                "__call__",
                Args::new([text_.clone()]).with("mask_code_consumers", Val::Bool(false)),
            )
            .await?;
        let normalized = world
            .call(
                &world
                    .look_up("cron.lifecycle_guard:_SHELL_LINE_CONTINUATION")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_GATEWAY_LIFECYCLE_PATTERN")
                            .await?,
                        "search",
                        Args::new([normalized.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let profile_match = world
            .call(
                &world
                    .look_up("cron.lifecycle_guard:_PROFILE_FLAG_LIFECYCLE_PATTERN")
                    .await?,
                "search",
                Args::new([normalized.clone()]),
            )
            .await?;
        if world.is_true(&profile_match).await? {
            let named = {
                let first_1 = world
                    .call(&profile_match, "group", Args::new([Val::Int(1)]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(&profile_match, "group", Args::new([Val::Int(2)]))
                        .await?
                }
            };
            if world.is_true(&named).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_named_profile_is_current",
                            Args::new([world
                                .call(
                                    &world.call(&named, "strip", Args::default()).await?,
                                    "strip",
                                    Args::new([text("\"'")]),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([normalized.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let segment = thing_3;
            let joined = world
                .call(&text(" "), "join", Args::new([segment.clone()]))
                .await?;
            if world.is_true(&joined).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_GATEWAY_LIFECYCLE_PATTERN")
                                    .await?,
                                "search",
                                Args::new([joined.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            let stripped = world
                .call(
                    &world
                        .look_up("cron.lifecycle_guard:_ARGV_LIST_PUNCTUATION")
                        .await?,
                    "sub",
                    Args::new([text(" "), joined.clone()]),
                )
                .await?;
            if (!equal(world, &stripped, &joined).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_GATEWAY_LIFECYCLE_PATTERN")
                                    .await?,
                                "search",
                                Args::new([stripped.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok({
            let first_4 = call(
                world,
                "cron.lifecycle_guard:_contains_launchctl_gateway_lifecycle",
                Args::new([normalized.clone()]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "cron.lifecycle_guard:contains_host_interpreter_kill",
                    Args::new([normalized.clone()]),
                )
                .await?
            }
        })
    })
}

/// `cron.lifecycle_guard:_LifecycleScanBudget.__init__`
fn lifecycle_scan_budget_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "bytes_remaining",
                world
                    .look_up("cron.lifecycle_guard:_MAX_LIFECYCLE_SCAN_BYTES")
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "lines_remaining",
                world
                    .look_up("cron.lifecycle_guard:_MAX_LIFECYCLE_SCAN_LINES")
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "paths_remaining",
                world
                    .look_up("cron.lifecycle_guard:_MAX_LIFECYCLE_SCAN_PATHS")
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "remote_reads_remaining",
                world
                    .look_up("cron.lifecycle_guard:_MAX_LIFECYCLE_SCAN_REMOTE_READS")
                    .await?,
            )
            .await?;
        world.set(&this, "failed_reads", Val::Int(0)).await?;
        world.set(&this, "refusal", Val::None).await?;
        world
            .set(
                &this,
                "scanned_bodies",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "read_texts", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "accepted_texts",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "body_levels", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_LifecycleScanBudget.charge_text`
fn lifecycle_scan_budget_charge_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut written_body = locals.take("written_body");
        let rescan = locals.take("rescan");
        if world.is_true(&rescan).await? {
            if !contains(world, &world.get(&this, "accepted_texts").await?, &text_).await? {
                return Ok(Val::Bool(false));
            }
            written_body = Val::Bool(true);
        }
        if world.is_true(&written_body).await?
            && (!contains(world, &world.get(&this, "scanned_bodies").await?, &text_).await?)
        {
            world
                .call(
                    &world.get(&this, "scanned_bodies").await?,
                    "add",
                    Args::new([text_.clone()]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &world.get(&this, "bytes_remaining").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let encoded = call(
            world,
            "builtins:len",
            Args::new([world
                .call(
                    &text_,
                    "encode",
                    Args::new([text("utf-8")]).with("errors", text("replace")),
                )
                .await?]),
        )
        .await?;
        if ordered(
            world,
            &encoded,
            &world.get(&this, "bytes_remaining").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let lines = op(
            world,
            Op::Add,
            &world.call(&text_, "count", Args::new([text("\n")])).await?,
            &Val::Int(1),
        )
        .await?;
        if ordered(
            world,
            &lines,
            &world.get(&this, "lines_remaining").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let longest = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&text_, "split", Args::new([text("\n")])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let line = thing_3;
                    all_1.push(call(world, "builtins:len", Args::new([line.clone()])).await?);
                }
                all_1
            })])
            .with("default", Val::Int(0)),
        )
        .await?;
        if ordered(
            world,
            &longest,
            &world
                .look_up("cron.lifecycle_guard:_MAX_LIFECYCLE_SCAN_LINE_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let own_4 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_4, "bytes_remaining").await?,
            &encoded,
        )
        .await?;
        world.set(&own_4, "bytes_remaining", new).await?;
        let own_5 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_5, "lines_remaining").await?,
            &lines,
        )
        .await?;
        world.set(&own_5, "lines_remaining", new).await?;
        if !world.is_true(&written_body).await? {
            world
                .call(
                    &world.get(&this, "accepted_texts").await?,
                    "add",
                    Args::new([text_.clone()]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_LifecycleScanBudget.charge_path`
fn lifecycle_scan_budget_charge_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "paths_remaining").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_1, "paths_remaining").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "paths_remaining", new).await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_LifecycleScanBudget.charge_remote_read`
fn lifecycle_scan_budget_charge_remote_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "remote_reads_remaining").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_1, "remote_reads_remaining").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "remote_reads_remaining", new).await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_capped_read_limit`
fn capped_read_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_bytes = locals.take("max_bytes");
        if max_bytes.is_none() {
            return world
                .look_up("cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_BYTES")
                .await;
        }
        call(
            world,
            "builtins:min",
            Args::new([
                world
                    .look_up("cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_BYTES")
                    .await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:int", Args::new([max_bytes.clone()])).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `cron.lifecycle_guard:_budget_exhausted`
fn budget_exhausted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let budget = locals.take("budget");
        let what = locals.take("what");
        let depth = locals.take("depth");
        world.call(&world.look_up("cron.lifecycle_guard:logger").await?, "warning", Args::new([text("lifecycle guard scan budget exhausted (%s at depth %d); failing closed — see _MAX_LIFECYCLE_SCAN_* in cron/lifecycle_guard.py"), what.clone(), depth.clone()])).await?;
        world
            .set(&budget, "refusal", {
                let mut shown_1 = String::new();
                shown_1.push_str("the scan budget was exhausted (");
                shown_1 += &shown(world, &what, ' ', "").await?;
                shown_1.push_str(" at depth ");
                shown_1 += &shown(world, &depth, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            })
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_refuse_unreadable`
fn refuse_unreadable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let budget = locals.take("budget");
        let path = locals.take("path");
        let reason = locals.take("reason");
        world
            .call(
                &world.look_up("cron.lifecycle_guard:logger").await?,
                "warning",
                Args::new([
                    text("lifecycle guard cannot scan referenced script %s: %s; failing closed"),
                    path.clone(),
                    reason.clone(),
                ]),
            )
            .await?;
        world.set(&budget, "refusal", reason.clone()).await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_split_logical_lines`
fn split_logical_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let lines = list(vec![]);
        let mut current = list(vec![]);
        let value_1 = Val::Bool(false);
        let mut in_single = value_1.clone();
        let mut in_double = value_1.clone();
        let mut escape = value_1.clone();
        let mut each_2 = Each::of(world, &text_).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let ch = thing_3;
            if world.is_true(&escape).await? {
                escape = Val::Bool(false);
            } else if equal(world, &ch, &text("\\")).await? {
                escape = Val::Bool(true);
            } else if (equal(world, &ch, &text("'")).await?) && !world.is_true(&in_double).await? {
                in_single = Val::Bool(!world.is_true(&in_single).await?);
            } else if (equal(world, &ch, &text("\"")).await?) && !world.is_true(&in_single).await? {
                in_double = Val::Bool(!world.is_true(&in_double).await?);
            } else if (equal(world, &ch, &text("\n")).await?)
                && !world.is_true(&in_single).await?
                && !world.is_true(&in_double).await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([world
                            .call(&text(""), "join", Args::new([current.clone()]))
                            .await?]),
                    )
                    .await?;
                current = list(vec![]);
                continue;
            }
            world
                .call(&current, "append", Args::new([ch.clone()]))
                .await?;
        }
        if world.is_true(&current).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world
                        .call(&text(""), "join", Args::new([current.clone()]))
                        .await?]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `cron.lifecycle_guard:_shlex_tokens`
fn shlex_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let punctuation_chars = locals.take("punctuation_chars");
        let lexer = call(
            world,
            "shlex:shlex",
            Args::new([line.clone()])
                .with("posix", Val::Bool(true))
                .with("punctuation_chars", punctuation_chars.clone()),
        )
        .await?;
        world
            .set(&lexer, "whitespace_split", Val::Bool(true))
            .await?;
        world.set(&lexer, "commenters", text("#")).await?;
        call(world, "builtins:list", Args::new([lexer.clone()])).await
    })
}

/// `cron.lifecycle_guard:_split_segments`
fn split_segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let keep_controls = locals.take("keep_controls");
        let mut segment = list(vec![]);
        let mut each_1 = Each::of(world, &tokens).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let token = thing_2;
            if world.is_true(&token).await?
                && (ordered(
                    world,
                    &call(world, "builtins:set", Args::new([token.clone()])).await?,
                    &world.look_up("cron.lifecycle_guard:_CONTROL_CHARS").await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                if world.is_true(&segment).await? {
                    locals.give(segment.clone()).await?;
                    segment = list(vec![]);
                }
                if world.is_true(&keep_controls).await? {
                    locals.give(list(vec![token.clone()])).await?;
                }
                continue;
            }
            world
                .call(&segment, "append", Args::new([token.clone()]))
                .await?;
        }
        if world.is_true(&segment).await? {
            locals.give(segment.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_iter_command_segments`
fn iter_command_segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut tokens = Val::None;
        let mut physical_line = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_split_logical_lines",
                Args::new([world
                    .call(&command, "replace", Args::new([text("\\\n"), text("")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let mut done_3 = block(async {
                tokens = call(
                    world,
                    "cron.lifecycle_guard:_shlex_tokens",
                    Args::new([line.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        let mut each_5 = Each::of(
                            world,
                            &world.call(&line, "splitlines", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            physical_line = thing_6;
                            let mut done_7 = block(async {
                                drop({
                                    let mut each_8 = Each::of(
                                        world,
                                        &call(
                                            world,
                                            "cron.lifecycle_guard:_split_segments",
                                            Args::new([call(
                                                world,
                                                "cron.lifecycle_guard:_shlex_tokens",
                                                Args::new([physical_line.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    )
                                    .await?;
                                    while let Some(thing_9) = each_8.next(world).await? {
                                        locals.give(thing_9).await?;
                                    }
                                    Val::None
                                });
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_10) = &done_7 {
                                let error_10 = error_10.clone();
                                if takes(world, &error_10, &world.name("builtins:ValueError")?)
                                    .await?
                                {
                                    done_7 = block(async {
                                        return Ok(Flow::Continue);
                                    })
                                    .await;
                                }
                            }
                            match done_7? {
                                Flow::Continue => continue,
                                Flow::Next | Flow::Return(_) | Flow::Break => {}
                            }
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            drop({
                let mut each_11 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_split_segments",
                        Args::new([tokens.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    locals.give(thing_12).await?;
                }
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_executable_name`
fn executable_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        Ok({
            let first_1 = world
                .get(
                    &call(
                        world,
                        "cron.lifecycle_guard:Path",
                        Args::new([token.clone()]),
                    )
                    .await?,
                    "name",
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                token.clone()
            }
        })
    })
}

/// `cron.lifecycle_guard:_peel_transparent_prefixes`
fn peel_transparent_prefixes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let mut index = locals.take("index");
        let mut token = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("cron.lifecycle_guard:_MAX_PREFIX_PEELS")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut _unused = thing_2;
            if ordered(
                world,
                &index,
                &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(index.clone());
            }
            let name = call(
                world,
                "cron.lifecycle_guard:_executable_name",
                Args::new([item(world, &segment, &index).await?]),
            )
            .await?;
            if !contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_TRANSPARENT_COMMAND_PREFIXES")
                    .await?,
                &name,
            )
            .await?
            {
                return Ok(index.clone());
            }
            let value_options = world
                .call(
                    &world
                        .look_up("cron.lifecycle_guard:_TRANSPARENT_PREFIX_VALUE_OPTIONS")
                        .await?,
                    "get",
                    Args::new([
                        name.clone(),
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ]),
                )
                .await?;
            index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            while ordered(
                world,
                &index,
                &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                token = item(world, &segment, &index).await?;
                if equal(world, &token, &text("--")).await? {
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                    break;
                }
                if contains(world, &value_options, &token).await? {
                    index = change(world, Op::Add, &index, &Val::Int(2)).await?;
                    continue;
                }
                if world
                    .is_true(
                        &world
                            .call(&token, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("cron.lifecycle_guard:_ENV_ASSIGNMENT")
                                        .await?,
                                    "match",
                                    Args::new([token.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                    continue;
                }
                break;
            }
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .call(
                            &world
                                .look_up("cron.lifecycle_guard:_TRANSPARENT_PREFIX_OPERANDS")
                                .await?,
                            "get",
                            Args::new([name.clone(), Val::Int(0)]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                _unused = thing_4;
                if (ordered(
                    world,
                    &index,
                    &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &segment, &index).await?,
                                    "startswith",
                                    Args::new([text("-")]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                }
            }
        }
        Ok(index.clone())
    })
}

/// `cron.lifecycle_guard:_command_token_index`
fn command_token_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([segment.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let token = part_6;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_ENV_ASSIGNMENT")
                                    .await?,
                                "match",
                                Args::new([token.clone()]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_1 = Some(i.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `cron.lifecycle_guard:_executed_command_index`
fn executed_command_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let mut index = call(
            world,
            "cron.lifecycle_guard:_command_token_index",
            Args::new([segment.clone()]),
        )
        .await?;
        if index.is_none() {
            return Ok(Val::None);
        }
        index = call(
            world,
            "cron.lifecycle_guard:_peel_transparent_prefixes",
            Args::new([segment.clone(), index.clone()]),
        )
        .await?;
        Ok(
            if ordered(
                world,
                &index,
                &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                index.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `cron.lifecycle_guard:contains_launchctl_submit_command`
fn contains_launchctl_submit_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut arguments = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            let index = call(
                world,
                "cron.lifecycle_guard:_executed_command_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if !index.is_none()
                && (equal(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_executable_name",
                        Args::new([item(world, &segment, &index).await?]),
                    )
                    .await?,
                    &text("launchctl"),
                )
                .await?)
            {
                arguments = item(
                    world,
                    &segment,
                    &slice(
                        world,
                        op(world, Op::Add, &index, &Val::Int(1)).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                if world.is_true(&arguments).await?
                    && (contains(
                        world,
                        &set(world, vec![text("submit"), text("bootstrap")]).await?,
                        &world
                            .call(
                                &item(world, &arguments, &Val::Int(0)).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:_mask_data_sink_arguments`
fn mask_data_sink_arguments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let lines_out = list(vec![]);
        let mut changed = Val::Bool(false);
        let mut tokens = Val::None;
        let mut segment = Val::None;
        let mut index = Val::None;
        let mut arguments = Val::None;
        let mut each_1 = Each::of(world, &{
            let first_3 = world.call(&text_, "splitlines", Args::default()).await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                list(vec![text_.clone()])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("cron.lifecycle_guard:_PIPE_TO_INTERPRETER")
                                .await?,
                            "search",
                            Args::new([line.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(&lines_out, "append", Args::new([line.clone()]))
                    .await?;
                continue;
            }
            let mut done_4 = block(async {
                tokens = call(
                    world,
                    "cron.lifecycle_guard:_shlex_tokens",
                    Args::new([line.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                    done_4 = block(async {
                        world
                            .call(&lines_out, "append", Args::new([line.clone()]))
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let rebuilt = list(vec![]);
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:_split_segments",
                    Args::new([tokens.clone()]).with("keep_controls", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                segment = thing_7;
                index = call(
                    world,
                    "cron.lifecycle_guard:_command_token_index",
                    Args::new([segment.clone()]),
                )
                .await?;
                if !index.is_none()
                    && (contains(
                        world,
                        &world
                            .look_up("cron.lifecycle_guard:_DATA_SINK_EXECUTABLES")
                            .await?,
                        &world
                            .get(
                                &call(
                                    world,
                                    "cron.lifecycle_guard:Path",
                                    Args::new([item(world, &segment, &index).await?]),
                                )
                                .await?,
                                "name",
                            )
                            .await?,
                    )
                    .await?)
                {
                    arguments = item(
                        world,
                        &segment,
                        &slice(
                            world,
                            op(world, Op::Add, &index, &Val::Int(1)).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                    if !({
                        let mut found_11 = false;
                        let mut each_13 = Each::of(world, &arguments).await?;
                        'search_12: while let Some(thing_14) = each_13.next(world).await? {
                            let argument = thing_14;
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &world
                                                .look_up(
                                                    "cron.lifecycle_guard:_DOT_COMMAND_ARGUMENT",
                                                )
                                                .await?,
                                            "match",
                                            Args::new([argument.clone()]),
                                        )
                                        .await?,
                                )
                                .await?
                                || {
                                    let mut found_15 = false;
                                    let mut each_17 = Each::of(
                                        world,
                                        &world
                                            .look_up(
                                                "cron.lifecycle_guard:_UNSAFE_DATA_ARG_MARKERS",
                                            )
                                            .await?,
                                    )
                                    .await?;
                                    'search_16: while let Some(thing_18) =
                                        each_17.next(world).await?
                                    {
                                        let marker = thing_18;
                                        if contains(world, &argument, &marker).await? {
                                            found_15 = true;
                                            break 'search_16;
                                        }
                                    }
                                    found_15
                                }
                            {
                                found_11 = true;
                                break 'search_12;
                            }
                        }
                        found_11
                    }) {
                        changed = Val::Bool(true);
                        world
                            .call(
                                &rebuilt,
                                "extend",
                                Args::new([item(
                                    world,
                                    &segment,
                                    &slice(
                                        world,
                                        Val::None,
                                        op(world, Op::Add, &index, &Val::Int(1)).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?]),
                            )
                            .await?;
                        world
                            .call(
                                &rebuilt,
                                "extend",
                                Args::new([list({
                                    let mut all_8 = Vec::new();
                                    let mut each_9 = Each::of(world, &arguments).await?;
                                    while let Some(thing_10) = each_9.next(world).await? {
                                        let _unused = thing_10;
                                        all_8.push(text("arg"));
                                    }
                                    all_8
                                })]),
                            )
                            .await?;
                        continue;
                    }
                }
                world
                    .call(&rebuilt, "extend", Args::new([segment.clone()]))
                    .await?;
            }
            world
                .call(
                    &lines_out,
                    "append",
                    Args::new([world
                        .call(&text(" "), "join", Args::new([rebuilt.clone()]))
                        .await?]),
                )
                .await?;
        }
        Ok(if world.is_true(&changed).await? {
            world
                .call(&text("\n"), "join", Args::new([lines_out.clone()]))
                .await?
        } else {
            text_.clone()
        })
    })
}

/// `cron.lifecycle_guard:_lifecycle_command_scan_with_data_exemption`
fn lifecycle_command_scan_with_data_exemption(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.lifecycle_guard:contains_gateway_lifecycle_command",
                    Args::new([text_.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let normalized = world
            .call(
                &world
                    .look_up("cron.lifecycle_guard:_SHELL_LINE_CONTINUATION")
                    .await?,
                "sub",
                Args::new([text(" "), text_.clone()]),
            )
            .await?;
        call(
            world,
            "cron.lifecycle_guard:contains_gateway_lifecycle_command",
            Args::new([call(
                world,
                "cron.lifecycle_guard:_mask_data_sink_arguments",
                Args::new([normalized.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `cron.lifecycle_guard:_is_nonlethal_signal`
fn is_nonlethal_signal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spec = locals.take("spec");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_NONLETHAL_KILL_SIGNALS")
                    .await?,
                &world
                    .call(
                        &world.call(&spec, "upper", Args::default()).await?,
                        "removeprefix",
                        Args::new([text("SIG")]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `cron.lifecycle_guard:_is_nonlethal_signal_option`
fn is_nonlethal_signal_option(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let arg = locals.take("arg");
        Ok({
            let first_3 = Val::Bool(
                equal(
                    world,
                    &item(
                        world,
                        &arg,
                        &slice(world, Val::None, Val::Int(1), Val::None).await?,
                    )
                    .await?,
                    &text("-"),
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = call(
                        world,
                        "cron.lifecycle_guard:_is_nonlethal_signal",
                        Args::new([world
                            .call(
                                &world
                                    .call(&arg, "removeprefix", Args::new([text("--signal=")]))
                                    .await?,
                                "lstrip",
                                Args::new([text("-")]),
                            )
                            .await?]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                contains(
                                    world,
                                    &Val::tuple([text("-s"), text("-n")]),
                                    &item(
                                        world,
                                        &arg,
                                        &slice(world, Val::None, Val::Int(2), Val::None).await?,
                                    )
                                    .await?,
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                call(
                                    world,
                                    "cron.lifecycle_guard:_is_nonlethal_signal",
                                    Args::new([item(
                                        world,
                                        &arg,
                                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?
                            } else {
                                first_1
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

/// `cron.lifecycle_guard:_is_pid_operand`
fn is_pid_operand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut token = locals.take("token");
        let pid = locals.take("pid");
        let group = locals.take("group");
        if (equal(
            world,
            &item(
                world,
                &token,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &text("+"),
        )
        .await?)
            || (world.is_true(&group).await?
                && (equal(
                    world,
                    &item(
                        world,
                        &token,
                        &slice(world, Val::None, Val::Int(1), Val::None).await?,
                    )
                    .await?,
                    &text("-"),
                )
                .await?))
        {
            token = item(
                world,
                &token,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        Ok({
            let first_2 = world.call(&token, "isascii", Args::default()).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world.call(&token, "isdecimal", Args::default()).await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world.call(&token, "lstrip", Args::new([text("0")])).await?,
                                &call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `cron.lifecycle_guard:_kill_targets_pid`
fn kill_targets_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let pid = locals.take("pid");
        let mut position = Val::Int(0);
        let mut signal_given = Val::Bool(false);
        let mut redirect = Val::None;
        while ordered(
            world,
            &position,
            &call(world, "builtins:len", Args::new([args_.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let arg = item(world, &args_, &position).await?;
            if equal(world, &arg, &text("--")).await? {
                return Ok(Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &item(
                            world,
                            &args_,
                            &slice(
                                world,
                                op(world, Op::Add, &position, &Val::Int(1)).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let token = thing_4;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "cron.lifecycle_guard:_is_pid_operand",
                                    Args::new([token.clone(), pid.clone()])
                                        .with("group", Val::Bool(true)),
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
            if (contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_KILL_LISTING_OPTIONS")
                    .await?,
                &arg,
            )
            .await?)
                || (!world.is_true(&signal_given).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_is_nonlethal_signal_option",
                                Args::new([arg.clone()]),
                            )
                            .await?,
                        )
                        .await?)
            {
                return Ok(Val::Bool(false));
            }
            if contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_KILL_SIGNAL_VALUE_OPTIONS")
                    .await?,
                &arg,
            )
            .await?
            {
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_is_nonlethal_signal",
                            Args::new([
                                if ordered(
                                    world,
                                    &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                    &call(world, "builtins:len", Args::new([args_.clone()]))
                                        .await?,
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?
                                {
                                    item(
                                        world,
                                        &args_,
                                        &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                    )
                                    .await?
                                } else {
                                    text("")
                                },
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::Bool(false));
                }
                signal_given = Val::Bool(true);
                position = change(world, Op::Add, &position, &Val::Int(2)).await?;
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_is_pid_operand",
                        Args::new([arg.clone(), pid.clone()]).with("group", signal_given.clone()),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
            if world
                .is_true(&{
                    redirect = world
                        .call(
                            &world
                                .look_up("cron.lifecycle_guard:_REDIRECT_OPERATOR_RE")
                                .await?,
                            "match",
                            Args::new([arg.clone()]),
                        )
                        .await?;
                    redirect.clone()
                })
                .await?
            {
                position = change(
                    world,
                    Op::Add,
                    &position,
                    &if equal(
                        world,
                        &world.call(&redirect, "end", Args::default()).await?,
                        &call(world, "builtins:len", Args::new([arg.clone()])).await?,
                    )
                    .await?
                    {
                        Val::Int(2)
                    } else {
                        Val::Int(1)
                    },
                )
                .await?;
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(&arg, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool({
                    let mut found_5 = false;
                    let mut each_7 = Each::of(
                        world,
                        &item(
                            world,
                            &args_,
                            &slice(
                                world,
                                op(world, Op::Add, &position, &Val::Int(1)).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let token = thing_8;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "cron.lifecycle_guard:_is_pid_operand",
                                    Args::new([token.clone(), pid.clone()])
                                        .with("group", Val::Bool(true)),
                                )
                                .await?,
                            )
                            .await?
                        {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                }));
            }
            signal_given = Val::Bool(true);
            position = change(world, Op::Add, &position, &Val::Int(1)).await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:_preview_words`
fn preview_words(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let words = list(vec![]);
        let mut current = list(vec![]);
        let [part_1, part_2] = unpack(world, &Val::tuple([text(""), Val::Bool(false)])).await?;
        let mut quote = part_1;
        let mut quoted = part_2;
        let mut each_3 = Each::of(world, &command).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let ch = thing_4;
            if world.is_true(&quote).await? || (!contains(world, &text(" \t"), &ch).await?) {
                if !world.is_true(&quote).await? && (contains(world, &text("'\""), &ch).await?) {
                    let [part_5, part_6] =
                        unpack(world, &Val::tuple([ch.clone(), Val::Bool(true)])).await?;
                    quote = part_5;
                    quoted = part_6;
                } else if equal(world, &ch, &quote).await? {
                    quote = text("");
                }
                world
                    .call(&current, "append", Args::new([ch.clone()]))
                    .await?;
            } else if world.is_true(&current).await? {
                world
                    .call(
                        &words,
                        "append",
                        Args::new([Val::tuple([
                            world
                                .call(&text(""), "join", Args::new([current.clone()]))
                                .await?,
                            quoted.clone(),
                        ])]),
                    )
                    .await?;
                let [part_7, part_8] =
                    unpack(world, &Val::tuple([list(vec![]), Val::Bool(false)])).await?;
                current = part_7;
                quoted = part_8;
            }
        }
        if world.is_true(&quote).await? {
            return Ok(Val::None);
        }
        if world.is_true(&current).await? {
            world
                .call(
                    &words,
                    "append",
                    Args::new([Val::tuple([
                        world
                            .call(&text(""), "join", Args::new([current.clone()]))
                            .await?,
                        quoted.clone(),
                    ])]),
                )
                .await?;
        }
        Ok(words.clone())
    })
}

/// `cron.lifecycle_guard:_is_stop_process_whatif_preview`
fn is_stop_process_whatif_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let words = call(
            world,
            "cron.lifecycle_guard:_preview_words",
            Args::new([command.clone()]),
        )
        .await?;
        if !world.is_true(&words).await?
            || world
                .is_true(
                    &item(
                        world,
                        &item(world, &words, &Val::Int(0)).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
            || (!contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_WHATIF_PREVIEW_COMMANDS")
                    .await?,
                &world
                    .call(
                        &item(
                            world,
                            &item(world, &words, &Val::Int(0)).await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let others = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &words).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let word_2 = part_4;
                let _unused = part_5;
                if !(!contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_WHATIF_SWITCHES")
                        .await?,
                    &world.call(&word_2, "lower", Args::default()).await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(word_2.clone());
            }
            all_1
        });
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &others).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let word_2 = thing_9;
                if world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_WHATIF_BOUND_RE")
                                    .await?,
                                "search",
                                Args::new([word_2.clone()]),
                            )
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "cron.lifecycle_guard:_WHATIF_PREVIEW_DISQUALIFIER_RE",
                                        )
                                        .await?,
                                    "search",
                                    Args::new([word_2.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Ok(Val::Bool(false));
        }
        let mut each_10 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:pairwise",
                Args::new([words.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13] = unpack(world, &thing_11).await?;
            let [part_14, part_15] = unpack(world, &part_12).await?;
            let mut previous = part_14;
            let _unused = part_15;
            let [part_16, part_17] = unpack(world, &part_13).await?;
            let word = part_16;
            let quoted = part_17;
            previous = world.call(&previous, "lower", Args::default()).await?;
            let after_value_param = {
                let first_19 = Val::Bool(
                    equal(
                        world,
                        &item(
                            world,
                            &previous,
                            &slice(world, Val::None, Val::Int(1), Val::None).await?,
                        )
                        .await?,
                        &text("-"),
                    )
                    .await?,
                );
                if world.is_true(&first_19).await? {
                    {
                        let first_18 = world
                            .call(&previous, "endswith", Args::new([text(":")]))
                            .await?;
                        if world.is_true(&first_18).await? {
                            first_18
                        } else {
                            Val::Bool(
                                (!contains(world, &previous, &text(":")).await?)
                                    && (!contains(
                                        world,
                                        &world
                                            .look_up("cron.lifecycle_guard:_STOP_PROCESS_SWITCHES")
                                            .await?,
                                        &previous,
                                    )
                                    .await?),
                            )
                        }
                    }
                } else {
                    first_19
                }
            };
            if !world.is_true(&quoted).await?
                && (contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_WHATIF_SWITCHES")
                        .await?,
                    &world.call(&word, "lower", Args::default()).await?,
                )
                .await?)
                && !world.is_true(&after_value_param).await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:_windows_killer_targets_pid`
fn windows_killer_targets_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut args_ = locals.take("args");
        let pid = locals.take("pid");
        let whatif_preview = locals.take("whatif_preview");
        args_ = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("\\s*,\\s*"),
                        text(","),
                        world
                            .call(&text(" "), "join", Args::new([args_.clone()]))
                            .await?,
                    ]),
                )
                .await?,
                "split",
                Args::default(),
            )
            .await?;
        let lowered = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &args_).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let arg = thing_3;
                all_1.push(world.call(&arg, "lower", Args::default()).await?);
            }
            all_1
        });
        if (equal(world, &name, &text("stop-process")).await?)
            && world.is_true(&whatif_preview).await?
        {
            return Ok(Val::Bool(false));
        }
        if (equal(world, &name, &text("taskkill")).await?)
            && (contains(world, &lowered, &text("/s")).await?)
        {
            return Ok(Val::Bool(false));
        }
        let flags = if equal(world, &name, &text("taskkill")).await? {
            Val::tuple([text("/pid"), text("-pid")])
        } else {
            Val::tuple([text("-id")])
        };
        let values = list(vec![]);
        let mut position = Val::Int(0);
        while ordered(
            world,
            &position,
            &call(world, "builtins:len", Args::new([args_.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let [part_4, part_5, part_6] = unpack(
                world,
                &world
                    .call(
                        &item(world, &lowered, &position).await?,
                        "partition",
                        Args::new([text(":")]),
                    )
                    .await?,
            )
            .await?;
            let flag = part_4;
            let colon = part_5;
            let inline = part_6;
            if contains(world, &flags, &flag).await? {
                world
                    .call(
                        &values,
                        "append",
                        Args::new([if world.is_true(&colon).await? {
                            inline.clone()
                        } else {
                            if ordered(
                                world,
                                &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?
                            {
                                item(
                                    world,
                                    &args_,
                                    &op(world, Op::Add, &position, &Val::Int(1)).await?,
                                )
                                .await?
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
            } else if (equal(world, &name, &text("stop-process")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &item(world, &lowered, &position).await?,
                                "startswith",
                                Args::new([text("-")]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &values,
                        "append",
                        Args::new([item(world, &args_, &position).await?]),
                    )
                    .await?;
            }
            if (equal(world, &name, &text("stop-process")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_STOP_PROCESS_VALUE_PARAMS")
                        .await?,
                    &flag,
                )
                .await?)
                && !world.is_true(&colon).await?
            {
                position = change(world, Op::Add, &position, &Val::Int(1)).await?;
            }
            position = change(world, Op::Add, &position, &Val::Int(1)).await?;
        }
        Ok(Val::Bool({
            let mut found_7 = false;
            let mut each_9 = Each::of(world, &values).await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let value = thing_10;
                let mut each_11 = Each::of(
                    world,
                    &world.call(&value, "split", Args::new([text(",")])).await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let part = thing_12;
                    if world
                        .is_true(
                            &call(
                                world,
                                "cron.lifecycle_guard:_is_pid_operand",
                                Args::new([part.clone(), pid.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
            }
            found_7
        }))
    })
}

/// `cron.lifecycle_guard:_string_runner_payload`
fn string_runner_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let args_ = locals.take("args");
        let flags = item(
            world,
            &world
                .look_up("cron.lifecycle_guard:_PID_SCAN_STRING_RUNNERS")
                .await?,
            &name,
        )
        .await?;
        if flags.is_none() {
            return world
                .call(&text(" "), "join", Args::new([args_.clone()]))
                .await;
        }
        let lowered = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &args_).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let arg = thing_3;
                all_1.push(world.call(&arg, "lower", Args::default()).await?);
            }
            all_1
        });
        Ok({
            let mut found_4 = None;
            let mut each_6 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([lowered.clone()])).await?,
            )
            .await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let i = part_8;
                let flag = part_9;
                if !(contains(world, &flags, &flag).await?) {
                    continue;
                }
                found_4 = Some(
                    world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([item(
                                world,
                                &args_,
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
                );
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => Val::None,
            }
        })
    })
}

/// `cron.lifecycle_guard:_targets_gateway_pid`
fn targets_gateway_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut command = locals.take("command");
        let gateway_pid = locals.shared("gateway_pid");
        let depth = locals.shared("depth");
        let mut rescan = locals.take("rescan");
        let strip_inert_heredoc_bodies = world
            .look_up("approval.detection.shell_heredoc:strip_inert_heredoc_bodies")
            .await?;
        rescan = {
            let first_1 = rescan.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.closure(
                    "cron.lifecycle_guard:_targets_gateway_pid.<locals>.<lambda>",
                    &[],
                    targets_gateway_pid_lambda,
                    vec![Param {
                        name: "text",
                        kind: "",
                        default: None,
                    }],
                    &[("depth", &depth), ("gateway_pid", &gateway_pid)],
                )
            }
        };
        let whatif_preview = {
            let first_2 = Val::Bool(equal(world, &depth.get(), &Val::Int(0)).await?);
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "cron.lifecycle_guard:_is_stop_process_whatif_preview",
                    Args::new([command.clone()]),
                )
                .await?
            } else {
                first_2
            }
        };
        command = world
            .call(
                &strip_inert_heredoc_bodies,
                "__call__",
                Args::new([command.clone()]),
            )
            .await?;
        if ordered(
            world,
            &depth.get(),
            &world
                .look_up("cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_DEPTH")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_PID_SCAN_SUBSTITUTION_RE")
                            .await?,
                        "finditer",
                        Args::new([command.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let match_ = thing_4;
                let body = if !world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?
                    .is_none()
                {
                    world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?
                } else {
                    world
                        .call(&match_, "group", Args::new([Val::Int(2)]))
                        .await?
                };
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_targets_gateway_pid",
                            Args::new([body.clone(), gateway_pid.get()]).with(
                                "depth",
                                op(world, Op::Add, &depth.get(), &Val::Int(1)).await?,
                            ),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        let mut token = Val::None;
        let mut redirect = Val::None;
        let mut payload = Val::None;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let mut segment = thing_6;
            let mut offset = Val::Int(0);
            while ordered(
                world,
                &offset,
                &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                token = item(world, &segment, &offset).await?;
                if contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_PID_SCAN_SYNTAX_PREFIXES")
                        .await?,
                    &token,
                )
                .await?
                {
                    offset = change(
                        world,
                        Op::Add,
                        &offset,
                        &if (equal(world, &token, &text("time")).await?)
                            && (equal(
                                world,
                                &item(
                                    world,
                                    &segment,
                                    &slice(
                                        world,
                                        op(world, Op::Add, &offset, &Val::Int(1)).await?,
                                        op(world, Op::Add, &offset, &Val::Int(2)).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                &list(vec![text("-p")]),
                            )
                            .await?)
                        {
                            Val::Int(2)
                        } else {
                            Val::Int(1)
                        },
                    )
                    .await?;
                } else if world
                    .is_true(&{
                        redirect = world
                            .call(
                                &world
                                    .look_up("cron.lifecycle_guard:_REDIRECT_OPERATOR_RE")
                                    .await?,
                                "match",
                                Args::new([token.clone()]),
                            )
                            .await?;
                        redirect.clone()
                    })
                    .await?
                {
                    offset = change(
                        world,
                        Op::Add,
                        &offset,
                        &if equal(
                            world,
                            &world.call(&redirect, "end", Args::default()).await?,
                            &call(world, "builtins:len", Args::new([token.clone()])).await?,
                        )
                        .await?
                        {
                            Val::Int(2)
                        } else {
                            Val::Int(1)
                        },
                    )
                    .await?;
                } else {
                    break;
                }
            }
            segment = item(
                world,
                &segment,
                &slice(world, offset.clone(), Val::None, Val::None).await?,
            )
            .await?;
            let index = call(
                world,
                "cron.lifecycle_guard:_executed_command_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if index.is_none() {
                continue;
            }
            let mut name = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "cron.lifecycle_guard:_executable_name",
                                Args::new([item(world, &segment, &index).await?]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "removesuffix",
                    Args::new([text(".exe")]),
                )
                .await?;
            name = if equal(world, &name, &text("spps")).await? {
                text("stop-process")
            } else {
                name.clone()
            };
            let args_ = item(
                world,
                &segment,
                &slice(
                    world,
                    op(world, Op::Add, &index, &Val::Int(1)).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            if (equal(world, &name, &text("kill")).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_kill_targets_pid",
                            Args::new([args_.clone(), gateway_pid.get()]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            if (contains(
                world,
                &Val::tuple([text("taskkill"), text("stop-process")]),
                &name,
            )
            .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_windows_killer_targets_pid",
                            Args::new([name.clone(), args_.clone(), gateway_pid.get()])
                                .with("whatif_preview", whatif_preview.clone()),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            if (contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_PID_SCAN_STRING_RUNNERS")
                    .await?,
                &name,
            )
            .await?)
                && (ordered(
                    world,
                    &depth.get(),
                    &world
                        .look_up("cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_DEPTH")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                payload = call(
                    world,
                    "cron.lifecycle_guard:_string_runner_payload",
                    Args::new([name.clone(), args_.clone()]),
                )
                .await?;
                if world.is_true(&payload).await?
                    && world
                        .is_true(
                            &world
                                .call(&rescan, "__call__", Args::new([payload.clone()]))
                                .await?,
                        )
                        .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.lifecycle_guard:_targets_gateway_pid.<locals>.<lambda>`
fn targets_gateway_pid_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let depth = locals.shared("depth");
        let gateway_pid = locals.shared("gateway_pid");
        Ok(call(
            world,
            "cron.lifecycle_guard:_targets_gateway_pid",
            Args::new([text_.clone(), gateway_pid.get()]).with(
                "depth",
                op(world, Op::Add, &depth.get(), &Val::Int(1)).await?,
            ),
        )
        .await?)
    })
}

/// `cron.lifecycle_guard:_direct_lifecycle_scan`
fn direct_lifecycle_scan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        Ok({
            let first_1 = call(
                world,
                "cron.lifecycle_guard:_lifecycle_command_scan_with_data_exemption",
                Args::new([command.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "cron.lifecycle_guard:contains_launchctl_submit_command",
                    Args::new([command.clone()]),
                )
                .await?
            }
        })
    })
}

/// `cron.lifecycle_guard:_resolve_lenient`
fn resolve_lenient(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &path,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
                    )
                    .await?,
            ));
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
                done_1 = block(async {
                    return Ok(Flow::Return(path.clone()));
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

/// `cron.lifecycle_guard:_is_cloud_placeholder_path`
fn is_cloud_placeholder_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let parts = world.get(&path, "parts").await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([parts.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let index = part_5;
                let part = part_6;
                if !world.is_true(&index).await? {
                    continue;
                }
                if (equal(
                    world,
                    &item(
                        world,
                        &parts,
                        &op(world, Op::Sub, &index, &Val::Int(1)).await?,
                    )
                    .await?,
                    &text("Library"),
                )
                .await?)
                    && (contains(
                        world,
                        &world
                            .look_up("cron.lifecycle_guard:_CLOUD_PLACEHOLDER_MARKERS")
                            .await?,
                        &part,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.lifecycle_guard:_on_cloud_path`
fn on_cloud_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = call(
                world,
                "cron.lifecycle_guard:_is_cloud_placeholder_path",
                Args::new([path.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "cron.lifecycle_guard:_is_cloud_placeholder_path",
                    Args::new([call(
                        world,
                        "cron.lifecycle_guard:_resolve_lenient",
                        Args::new([path.clone()]),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

/// `cron.lifecycle_guard:_expand_candidate_path`
fn expand_candidate_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        if !world.is_true(&candidate).await?
            || (contains(world, &candidate, &text("\u{0}")).await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "cron.lifecycle_guard:Path",
                            Args::new([candidate.clone()]),
                        )
                        .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_resolved_or_nothing`
fn resolved_or_nothing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let cwd = locals.take("cwd");
        let mut path = call(
            world,
            "cron.lifecycle_guard:_expand_candidate_path",
            Args::new([candidate.clone()]),
        )
        .await?;
        if path.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
            .await?)
        {
            let mut done_1 = block(async {
                path = op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "cron.lifecycle_guard:Path",
                        Args::new([{
                            let first_2 = cwd.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                world
                                    .call(
                                        &world.look_up("cron.lifecycle_guard:Path").await?,
                                        "cwd",
                                        Args::default(),
                                    )
                                    .await?
                            }
                        }]),
                    )
                    .await?,
                    &path,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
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
        }
        locals.give(path.clone()).await?;
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_resolve_script_path`
fn resolve_script_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let raw = call(
            world,
            "cron.lifecycle_guard:_expand_candidate_path",
            Args::new([script_path.clone()]),
        )
        .await?;
        if raw.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_true(&world.call(&raw, "is_absolute", Args::default()).await?)
            .await?
        {
            return Ok(raw.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        &text("scripts"),
                    )
                    .await?,
                    &raw,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_resolve_script_directory`
fn resolve_script_directory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let mut done_1 = block(async {
            let path = call(
                world,
                "cron.lifecycle_guard:_resolve_script_path",
                Args::new([script_path.clone()]),
            )
            .await?;
            if !path.is_none()
                && world
                    .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
                    .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&path, "parent").await?]),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_iter_option_values`
fn iter_option_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let start = locals.take("start");
        let option = locals.take("option");
        let prefix = op(world, Op::Add, &option, &text("=")).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(world, Op::Add, &start, &Val::Int(1)).await?,
                    call(world, "builtins:len", Args::new([segment.clone()])).await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let position = thing_2;
            let token = item(world, &segment, &position).await?;
            if (equal(world, &token, &option).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &position, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                locals
                    .give(
                        item(
                            world,
                            &segment,
                            &op(world, Op::Add, &position, &Val::Int(1)).await?,
                        )
                        .await?,
                    )
                    .await?;
            } else if world
                .is_true(
                    &world
                        .call(&token, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        item(
                            world,
                            &token,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_references_at`
fn references_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let index = locals.take("index");
        let cwd = locals.take("cwd");
        if ordered(
            world,
            &index,
            &call(world, "builtins:len", Args::new([segment.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let executable = item(world, &segment, &index).await?;
        let executable_name = call(
            world,
            "cron.lifecycle_guard:_executable_name",
            Args::new([executable.clone()]),
        )
        .await?;
        if contains(
            world,
            &set(world, vec![text("."), text("source")]).await?,
            &executable_name,
        )
        .await?
        {
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([segment.clone()])).await?,
                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                drop({
                    let mut each_1 = Each::of(
                        world,
                        &world
                            .iterator(&list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "cron.lifecycle_guard:_resolved_or_nothing",
                                        Args::new([
                                            item(
                                                world,
                                                &segment,
                                                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                                            )
                                            .await?,
                                            cwd.clone(),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let path = thing_5;
                                    all_3.push(Val::tuple([path.clone(), Val::Bool(true)]));
                                }
                                all_3
                            }))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_2) = each_1.next(world).await? {
                        locals.give(thing_2).await?;
                    }
                    Val::None
                });
            }
            return Ok(Val::None);
        }
        if contains(
            world,
            &world
                .look_up("cron.lifecycle_guard:_SHELL_EXECUTABLES")
                .await?,
            &executable_name,
        )
        .await?
        {
            let arguments = item(
                world,
                &segment,
                &slice(
                    world,
                    op(world, Op::Add, &index, &Val::Int(1)).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let mut arg_index = Val::Int(0);
            while ordered(
                world,
                &arg_index,
                &call(world, "builtins:len", Args::new([arguments.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                let argument = item(world, &arguments, &arg_index).await?;
                if equal(world, &argument, &text("--")).await? {
                    arg_index = change(world, Op::Add, &arg_index, &Val::Int(1)).await?;
                    break;
                }
                if contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_SHELL_COMMAND_FLAGS")
                        .await?,
                    &argument,
                )
                .await?
                {
                    break;
                }
                if contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_SHELL_OPTIONS_WITH_VALUES")
                        .await?,
                    &argument,
                )
                .await?
                {
                    arg_index = change(world, Op::Add, &arg_index, &Val::Int(2)).await?;
                    continue;
                }
                if world
                    .is_true(
                        &world
                            .call(&argument, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?
                {
                    arg_index = change(world, Op::Add, &arg_index, &Val::Int(1)).await?;
                    continue;
                }
                break;
            }
            if (ordered(
                world,
                &arg_index,
                &call(world, "builtins:len", Args::new([arguments.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (!contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_SHELL_COMMAND_FLAGS")
                        .await?,
                    &item(world, &arguments, &arg_index).await?,
                )
                .await?)
            {
                drop({
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .iterator(&list({
                                let mut all_8 = Vec::new();
                                let mut each_9 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "cron.lifecycle_guard:_resolved_or_nothing",
                                        Args::new([
                                            item(world, &arguments, &arg_index).await?,
                                            cwd.clone(),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let path = thing_10;
                                    all_8.push(Val::tuple([path.clone(), Val::Bool(true)]));
                                }
                                all_8
                            }))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        locals.give(thing_7).await?;
                    }
                    Val::None
                });
            }
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(&executable, "strip", Args::new([text("/")]))
                    .await?,
            )
            .await?
            && ((contains(world, &executable, &text("/")).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &executable,
                                "endswith",
                                Args::new([Val::tuple([text(".sh"), text(".bash"), text(".zsh")])]),
                            )
                            .await?,
                    )
                    .await?)
        {
            drop({
                let mut each_11 = Each::of(
                    world,
                    &world
                        .iterator(&list({
                            let mut all_13 = Vec::new();
                            let mut each_14 = Each::of(
                                world,
                                &call(
                                    world,
                                    "cron.lifecycle_guard:_resolved_or_nothing",
                                    Args::new([executable.clone(), cwd.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_15) = each_14.next(world).await? {
                                let path = thing_15;
                                all_13.push(Val::tuple([path.clone(), Val::Bool(false)]));
                            }
                            all_13
                        }))
                        .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    locals.give(thing_12).await?;
                }
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_iter_referenced_shell_scripts`
fn iter_referenced_shell_scripts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let cwd = locals.take("cwd");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            let index = call(
                world,
                "cron.lifecycle_guard:_command_token_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if index.is_none() {
                continue;
            }
            drop({
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_references_at",
                        Args::new([segment.clone(), index.clone(), cwd.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    locals.give(thing_4).await?;
                }
                Val::None
            });
            let peeled = call(
                world,
                "cron.lifecycle_guard:_peel_transparent_prefixes",
                Args::new([segment.clone(), index.clone()]),
            )
            .await?;
            if !equal(world, &peeled, &index).await? {
                drop({
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "cron.lifecycle_guard:_references_at",
                            Args::new([segment.clone(), peeled.clone(), cwd.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        locals.give(thing_6).await?;
                    }
                    Val::None
                });
            }
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_iter_shell_command_payloads`
fn iter_shell_command_payloads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut option = Val::None;
        let mut arg_index = Val::None;
        let mut argument = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_command_segments",
                Args::new([command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            let mut index = call(
                world,
                "cron.lifecycle_guard:_command_token_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if index.is_none() {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("cron.lifecycle_guard:_STRING_COMMAND_OPTIONS")
                            .await?,
                        "get",
                        Args::new([
                            call(
                                world,
                                "cron.lifecycle_guard:_executable_name",
                                Args::new([item(world, &segment, &index).await?]),
                            )
                            .await?,
                            Val::tuple([]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                option = thing_4;
                drop({
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "cron.lifecycle_guard:_iter_option_values",
                            Args::new([segment.clone(), index.clone(), option.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        locals.give(thing_6).await?;
                    }
                    Val::None
                });
            }
            index = call(
                world,
                "cron.lifecycle_guard:_executed_command_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if index.is_none()
                || (!contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_SHELL_EXECUTABLES")
                        .await?,
                    &call(
                        world,
                        "cron.lifecycle_guard:_executable_name",
                        Args::new([item(world, &segment, &index).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let arguments = item(
                world,
                &segment,
                &slice(
                    world,
                    op(world, Op::Add, &index, &Val::Int(1)).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([item(
                        world,
                        &arguments,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                arg_index = part_9;
                argument = part_10;
                if contains(
                    world,
                    &world
                        .look_up("cron.lifecycle_guard:_SHELL_COMMAND_FLAGS")
                        .await?,
                    &argument,
                )
                .await?
                {
                    locals
                        .give(
                            item(
                                world,
                                &arguments,
                                &op(world, Op::Add, &arg_index, &Val::Int(1)).await?,
                            )
                            .await?,
                        )
                        .await?;
                    break;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_interpreter_is_shell`
fn interpreter_is_shell(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_text = locals.take("script_text");
        if !(world
            .is_true(
                &world
                    .call(&script_text, "startswith", Args::new([text("#!")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let words = world
            .call(
                &item(
                    world,
                    &world
                        .call(
                            &item(
                                world,
                                &script_text,
                                &slice(world, Val::Int(2), Val::None, Val::None).await?,
                            )
                            .await?,
                            "split",
                            Args::new([text("\n"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                "split",
                Args::default(),
            )
            .await?;
        let mut interpreter = if world.is_true(&words).await? {
            call(
                world,
                "cron.lifecycle_guard:_executable_name",
                Args::new([item(world, &words, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            text("")
        };
        if equal(world, &interpreter, &text("env")).await? {
            interpreter = call(
                world,
                "cron.lifecycle_guard:_env_interpreter",
                Args::new([item(
                    world,
                    &words,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::Bool(
            world
                .call(
                    &world
                        .look_up("cron.lifecycle_guard:_NON_SHELL_INTERPRETER_RE")
                        .await?,
                    "fullmatch",
                    Args::new([interpreter.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `cron.lifecycle_guard:_env_interpreter`
fn env_interpreter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let words = locals.take("words");
        let rest = call(world, "builtins:iter", Args::new([words.clone()])).await?;
        let mut each_1 = Each::of(world, &rest).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let word = thing_2;
            if contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_ENV_OPTIONS_WITH_VALUES")
                    .await?,
                &word,
            )
            .await?
            {
                call(world, "builtins:next", Args::new([rest.clone(), Val::None])).await?;
            } else if world
                .is_true(
                    &world
                        .call(&word, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?
            {
                if !contains(
                    world,
                    &world.look_up("cron.lifecycle_guard:_ENV_FLAGS").await?,
                    &word,
                )
                .await?
                {
                    return Ok(text(""));
                }
            } else if !contains(world, &word, &text("=")).await? {
                return call(
                    world,
                    "cron.lifecycle_guard:_executable_name",
                    Args::new([word.clone()]),
                )
                .await;
            }
        }
        Ok(text(""))
    })
}

/// `cron.lifecycle_guard:_soft_target_is_shell`
fn soft_target_is_shell(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let text_ = locals.take("text");
        let written = locals.take("written");
        if world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("#!")]))
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "cron.lifecycle_guard:_interpreter_is_shell",
                Args::new([text_.clone()]),
            )
            .await;
        }
        let suffix = world
            .call(&world.get(&path, "suffix").await?, "lower", Args::default())
            .await?;
        if (contains(
            world,
            &world
                .look_up("cron.lifecycle_guard:_SHELL_SUFFIXES")
                .await?,
            &suffix,
        )
        .await?)
            || (world.is_true(&written).await? && !world.is_true(&suffix).await?)
        {
            return Ok(Val::Bool(true));
        }
        if contains(
            world,
            &world
                .look_up("cron.lifecycle_guard:_NON_SHELL_SUFFIXES")
                .await?,
            &suffix,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([op(
                        world,
                        Op::And,
                        &world
                            .get(
                                &world.call(&path, "stat", Args::default()).await?,
                                "st_mode",
                            )
                            .await?,
                        &Val::Int(73),
                    )
                    .await?]),
                )
                .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_heredoc_write_targets`
fn heredoc_write_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit = locals.take("unit");
        let mut tokens = Val::None;
        let mut done_1 = block(async {
            tokens = call(
                world,
                "cron.lifecycle_guard:_shlex_tokens",
                Args::new([unit.clone(), text(";&|()<>")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        let mut token = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_split_segments",
                Args::new([tokens.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let segment = thing_4;
            let index = call(
                world,
                "cron.lifecycle_guard:_executed_command_index",
                Args::new([segment.clone()]),
            )
            .await?;
            if index.is_none()
                || (!contains(
                    world,
                    &set(world, vec![text("cat"), text("tee")]).await?,
                    &call(
                        world,
                        "cron.lifecycle_guard:_executable_name",
                        Args::new([item(world, &segment, &index).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let mut operator = Val::None;
            let mut each_5 = Each::of(
                world,
                &item(
                    world,
                    &segment,
                    &slice(
                        world,
                        op(world, Op::Add, &index, &Val::Int(1)).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                token = thing_6;
                if !operator.is_none() {
                    if contains(
                        world,
                        &set(
                            world,
                            vec![text(">"), text(">>"), text(">|"), text("&>"), text("&>>")],
                        )
                        .await?,
                        &operator,
                    )
                    .await?
                    {
                        locals.give(token.clone()).await?;
                    }
                    operator = Val::None;
                } else if ordered(
                    world,
                    &call(world, "builtins:set", Args::new([token.clone()])).await?,
                    &call(world, "builtins:set", Args::new([text("<>|&")])).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    operator = token.clone();
                } else if (equal(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_executable_name",
                        Args::new([item(world, &segment, &index).await?]),
                    )
                    .await?,
                    &text("tee"),
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(&token, "startswith", Args::new([text("-")]))
                                .await?,
                        )
                        .await?)
                {
                    locals.give(token.clone()).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:_collect_heredoc_written_scripts`
fn collect_heredoc_written_scripts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let cwd = locals.take("cwd");
        let mut written = locals.take("written");
        let iter_heredoc_bodies = world
            .look_up("approval.detection.shell_heredoc:iter_heredoc_bodies")
            .await?;
        written = if written.is_none() {
            NewDict::default().done()
        } else {
            written.clone()
        };
        let mut target = Val::None;
        let mut path = Val::None;
        let mut bodies = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &iter_heredoc_bodies,
                    "__call__",
                    Args::new([command.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let unit = part_3;
            let body = part_4;
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:_heredoc_write_targets",
                    Args::new([unit.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                target = thing_6;
                let mut each_7 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_resolved_or_nothing",
                        Args::new([target.clone(), cwd.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    path = thing_8;
                    bodies = world
                        .call(
                            &written,
                            "setdefault",
                            Args::new([
                                call(
                                    world,
                                    "cron.lifecycle_guard:_resolve_lenient",
                                    Args::new([path.clone()]),
                                )
                                .await?,
                                list(vec![]),
                            ]),
                        )
                        .await?;
                    if !contains(world, &bodies, &body).await? {
                        world
                            .call(&bodies, "append", Args::new([body.clone()]))
                            .await?;
                    }
                }
            }
        }
        Ok(written.clone())
    })
}

/// `cron.lifecycle_guard:_walk_candidates`
fn walk_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let walk_command = locals.take("walk_command");
        let cwd = locals.take("cwd");
        let executed = locals.take("executed");
        let soft = locals.take("soft");
        let mut candidates = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:_iter_referenced_shell_scripts",
                    Args::new([walk_command.clone()]).with("cwd", cwd.clone()),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path = part_4;
                let by_shell = part_5;
                all_1.push(Val::tuple([
                    path.clone(),
                    executed.clone(),
                    by_shell.clone(),
                    soft.clone(),
                ]));
            }
            all_1
        });
        if !equal(world, &walk_command, &command).await? {
            candidates = change(
                world,
                Op::Add,
                &candidates,
                &list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &call(
                            world,
                            "cron.lifecycle_guard:_iter_referenced_shell_scripts",
                            Args::new([command.clone()]).with("cwd", cwd.clone()),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let path = part_9;
                        let by_shell = part_10;
                        all_6.push(Val::tuple([
                            path.clone(),
                            Val::Bool(false),
                            by_shell.clone(),
                            Val::Bool(false),
                        ]));
                    }
                    all_6
                }),
            )
            .await?;
        }
        Ok(candidates.clone())
    })
}

/// `cron.lifecycle_guard:_claim_visit`
fn claim_visit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let visited = locals.take("visited");
        let key = locals.take("key");
        let need = locals.take("need");
        if ordered(
            world,
            &world
                .call(&visited, "get", Args::new([key.clone(), Val::Int(-1)]))
                .await?,
            &need,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        put_item(world, &visited, &key, need.clone()).await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.lifecycle_guard:_pending_written_bodies`
fn pending_written_bodies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let written = locals.take("written");
        let checked = locals.take("checked");
        let resolved = locals.take("resolved");
        let need = locals.take("need");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&written, "get", Args::new([resolved.clone(), list(vec![])]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let body = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_claim_visit",
                            Args::new([
                                checked.clone(),
                                Val::tuple([resolved.clone(), body.clone()]),
                                need.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(body.clone());
            }
            all_1
        }))
    })
}

/// `cron.lifecycle_guard:_reader_argv`
fn reader_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let byte_limit = locals.take("byte_limit");
        Ok(list(vec![
            world.look_up("sys:executable").await?,
            text("-I"),
            text("-S"),
            text("-B"),
            world
                .get(
                    &world.look_up("cron.lifecycle_guard:script_reader").await?,
                    "__file__",
                )
                .await?,
            call(world, "builtins:str", Args::new([path.clone()])).await?,
            call(world, "builtins:str", Args::new([byte_limit.clone()])).await?,
        ]))
    })
}

/// `cron.lifecycle_guard:_read_referenced_script_checked`
fn read_referenced_script_checked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let max_bytes = locals.take("max_bytes");
        let budget = locals.take("budget");
        let has_live_connection = world
            .look_up("hermes_cli.sqlite_safe_read:has_live_connection")
            .await?;
        let mut metadata = Val::None;
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_on_cloud_path",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::tuple([Val::None, Val::Bool(true), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("`");
                    shown_2 += &shown(world, &path, ' ', "").await?;
                    shown_2.push_str("` ");
                    shown_2 += &shown(
                        world,
                        &item(
                            world,
                            &world
                                .look_up("cron.lifecycle_guard:_READER_REASONS")
                                .await?,
                            &world
                                .get(
                                    &world.look_up("cron.lifecycle_guard:script_reader").await?,
                                    "REASON_CLOUD",
                                )
                                .await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }])));
            }
            if world
                .is_true(
                    &world
                        .call(&has_live_connection, "__call__", Args::new([path.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::tuple([Val::None, Val::Bool(true), {
                    let mut shown_3 = String::new();
                    shown_3.push_str("`");
                    shown_3 += &shown(world, &path, ' ', "").await?;
                    shown_3.push_str("` is a SQLite database open in this gateway process");
                    Val::from(shown_3)
                }])));
            }
            let mut done_4 = block(async {
                metadata = world.call(&path, "stat", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:FileNotFoundError")?,
                        world.name("builtins:NotADirectoryError")?,
                    ]),
                )
                .await?
                {
                    done_4 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            Val::None,
                            Val::Bool(false),
                            Val::None,
                        ])));
                    })
                    .await;
                } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_4 = block(async {
                        metadata = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::None,
                        Val::Bool(false),
                        Val::None,
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !metadata.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISDIR",
                        Args::new([world.get(&metadata, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false), Val::None]));
        }
        call(
            world,
            "cron.lifecycle_guard:_read_referenced_script_isolated",
            Args::new([path.clone()])
                .with("max_bytes", max_bytes.clone())
                .with("budget", budget.clone()),
        )
        .await
    })
}

/// `cron.lifecycle_guard:_reader_failed`
fn reader_failed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let budget = locals.take("budget");
        let reason = locals.take("reason");
        if !budget.is_none() {
            let own_1 = budget.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "failed_reads").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "failed_reads", new).await?;
        }
        Ok(Val::tuple([Val::None, Val::Bool(true), reason.clone()]))
    })
}

/// `cron.lifecycle_guard:_read_referenced_script_isolated`
fn read_referenced_script_isolated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let max_bytes = locals.take("max_bytes");
        let budget = locals.take("budget");
        let bounded_probe_run = world
            .look_up("hermes_cli._subprocess_compat:bounded_probe_run")
            .await?;
        let timed_out = {
            let mut shown_1 = String::new();
            shown_1.push_str("`");
            shown_1 += &shown(world, &path, ' ', "").await?;
            shown_1.push_str("` could not be read within the ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_WORKER_TIMEOUT_S")
                    .await?,
                ' ',
                "g",
            )
            .await?;
            shown_1.push_str(" s scan time limit");
            Val::from(shown_1)
        };
        let mut result = Val::None;
        let mut done_2 = block(async {
            result = world
                .call(
                    &bounded_probe_run,
                    "__call__",
                    Args::new([call(
                        world,
                        "cron.lifecycle_guard:_reader_argv",
                        Args::new([
                            path.clone(),
                            call(
                                world,
                                "cron.lifecycle_guard:_capped_read_limit",
                                Args::new([max_bytes.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?])
                    .with(
                        "timeout",
                        world
                            .look_up("cron.lifecycle_guard:_WORKER_TIMEOUT_S")
                            .await?,
                    )
                    .with("text", Val::Bool(false))
                    .with("raise_on_spawn_failure", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
world.call(&world.look_up("cron.lifecycle_guard:logger").await?, "warning", Args::new([text("lifecycle guard could not start its script reader")]).with("exc_info", error_3.clone())).await?;
return Ok(Flow::Return(call(world, "cron.lifecycle_guard:_reader_failed", Args::new([budget.clone(), { let mut shown_4 = String::new();
shown_4.push_str("`");
shown_4 += &shown(world, &path, ' ', "").await?;
shown_4.push_str("` could not be checked: the guard's reader process failed to start");
Val::from(shown_4) }])).await?));
}).await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if result.is_none() {
            return call(
                world,
                "cron.lifecycle_guard:_reader_failed",
                Args::new([budget.clone(), timed_out.clone()]),
            )
            .await;
        }
        let output = {
            let first_5 = world.get(&result, "stdout").await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::from(Vec::new())
            }
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &output,
                        "endswith",
                        Args::new([world
                            .get(
                                &world.look_up("cron.lifecycle_guard:script_reader").await?,
                                "END",
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "cron.lifecycle_guard:_reader_failed",
                Args::new([budget.clone(), {
                    let mut shown_6 = String::new();
                    shown_6.push_str("`");
                    shown_6 += &shown(world, &path, ' ', "").await?;
                    shown_6.push_str("` could not be checked: the guard's reader process failed");
                    Val::from(shown_6)
                }]),
            )
            .await;
        }
        let [part_7, part_8] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &output,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?,
                item(
                    world,
                    &output,
                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let tag = part_7;
        let payload = part_8;
        if equal(
            world,
            &tag,
            &world
                .get(
                    &world.look_up("cron.lifecycle_guard:script_reader").await?,
                    "TEXT",
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::tuple([
                world
                    .call(
                        &payload,
                        "decode",
                        Args::new([text("utf-8")]).with("errors", text("replace")),
                    )
                    .await?,
                Val::Bool(false),
                Val::None,
            ]));
        }
        if (equal(
            world,
            &tag,
            &world
                .get(
                    &world.look_up("cron.lifecycle_guard:script_reader").await?,
                    "SKIP",
                )
                .await?,
        )
        .await?)
            && !world.is_true(&payload).await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false), Val::None]));
        }
        if (equal(
            world,
            &tag,
            &world
                .get(
                    &world.look_up("cron.lifecycle_guard:script_reader").await?,
                    "UNSAFE",
                )
                .await?,
        )
        .await?)
            && (contains(
                world,
                &world
                    .look_up("cron.lifecycle_guard:_READER_REASONS")
                    .await?,
                &payload,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::Bool(true), {
                let mut shown_9 = String::new();
                shown_9.push_str("`");
                shown_9 += &shown(world, &path, ' ', "").await?;
                shown_9.push_str("` ");
                shown_9 += &shown(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("cron.lifecycle_guard:_READER_REASONS")
                            .await?,
                        &payload,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_9)
            }]));
        }
        call(
            world,
            "cron.lifecycle_guard:_reader_failed",
            Args::new([budget.clone(), {
                let mut shown_10 = String::new();
                shown_10.push_str("`");
                shown_10 += &shown(world, &path, ' ', "").await?;
                shown_10.push_str("` could not be checked: the guard's reader process failed");
                Val::from(shown_10)
            }]),
        )
        .await
    })
}

/// `cron.lifecycle_guard:_sanitize_remote_script_text`
fn sanitize_remote_script_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let max_bytes = locals.take("max_bytes");
        if !world.is_true(&text_).await? || (contains(world, &text_, &text("\u{0}")).await?) {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        let byte_limit = call(
            world,
            "cron.lifecycle_guard:_capped_read_limit",
            Args::new([max_bytes.clone()]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &byte_limit,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(true)]));
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &text_,
                        "encode",
                        Args::new([text("utf-8")]).with("errors", text("replace")),
                    )
                    .await?]),
            )
            .await?,
            &byte_limit,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(true)]));
        }
        Ok(Val::tuple([text_.clone(), Val::Bool(false)]))
    })
}

/// `cron.lifecycle_guard:_read_script_for_scanning`
fn read_script_for_scanning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let resolved = call(
            world,
            "cron.lifecycle_guard:_resolve_script_path",
            Args::new([script_path.clone()]),
        )
        .await?;
        if resolved.is_none() {
            return Ok(Val::tuple([text(""), Val::None]));
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_read_referenced_script_checked",
                Args::new([resolved.clone()]),
            )
            .await?,
        )
        .await?;
        let script_text = part_1;
        let unsafe_ = part_2;
        let reason = part_3;
        if world.is_true(&unsafe_).await? {
            return Ok(Val::tuple([text(""), reason.clone()]));
        }
        Ok(Val::tuple([
            {
                let first_4 = script_text.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("")
                }
            },
            Val::None,
        ]))
    })
}

/// `cron.lifecycle_guard:_read_walk_candidate`
fn read_walk_candidate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let candidate_executed = locals.take("candidate_executed");
        let budget = locals.take("budget");
        let read_remote_script = locals.take("read_remote_script");
        let depth = locals.take("depth");
        if !(world
            .is_true(&world.call(&budget, "charge_path", Args::default()).await?)
            .await?)
        {
            if world.is_true(&candidate_executed).await? {
                return Ok(Val::tuple([
                    Val::None,
                    call(
                        world,
                        "cron.lifecycle_guard:_budget_exhausted",
                        Args::new([budget.clone(), text("paths"), depth.clone()]),
                    )
                    .await?,
                ]));
            }
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        let failed_before = world.get(&budget, "failed_reads").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_read_referenced_script_checked",
                Args::new([script_path.clone()])
                    .with("max_bytes", world.get(&budget, "bytes_remaining").await?)
                    .with("budget", budget.clone()),
            )
            .await?,
        )
        .await?;
        let mut script_text = part_1;
        let mut unsafe_ = part_2;
        let reason = part_3;
        if world.is_true(&unsafe_).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_unsafe_read_refuses",
                        Args::new([
                            budget.clone(),
                            failed_before.clone(),
                            candidate_executed.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::tuple([
                    Val::None,
                    call(
                        world,
                        "cron.lifecycle_guard:_refuse_unreadable",
                        Args::new([budget.clone(), script_path.clone(), {
                            let first_5 = reason.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("`");
                                    shown_4 += &shown(world, &script_path, ' ', "").await?;
                                    shown_4.push_str("` could not be read");
                                    Val::from(shown_4)
                                }
                            }
                        }]),
                    )
                    .await?,
                ]));
            }
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        if script_text.is_none() && !read_remote_script.is_none() {
            if !(world
                .is_true(
                    &world
                        .call(&budget, "charge_remote_read", Args::default())
                        .await?,
                )
                .await?)
            {
                if world.is_true(&candidate_executed).await? {
                    return Ok(Val::tuple([
                        Val::None,
                        call(
                            world,
                            "cron.lifecycle_guard:_budget_exhausted",
                            Args::new([budget.clone(), text("remote reads"), depth.clone()]),
                        )
                        .await?,
                    ]));
                }
                return Ok(Val::tuple([Val::None, Val::Bool(false)]));
            }
            let [part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:_sanitize_remote_script_text",
                    Args::new([world
                        .call(
                            &read_remote_script,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([script_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?])
                    .with("max_bytes", world.get(&budget, "bytes_remaining").await?),
                )
                .await?,
            )
            .await?;
            script_text = part_6;
            unsafe_ = part_7;
            if world.is_true(&unsafe_).await? {
                if world.is_true(&candidate_executed).await? {
                    return Ok(Val::tuple([
                        Val::None,
                        call(
                            world,
                            "cron.lifecycle_guard:_refuse_unreadable",
                            Args::new([budget.clone(), script_path.clone(), {
                                let mut shown_8 = String::new();
                                shown_8.push_str("`");
                                shown_8 += &shown(world, &script_path, ' ', "").await?;
                                shown_8.push_str("` read from the backend exceeds the scan cap (");
                                shown_8 += &shown(
                                    world,
                                    &world
                                        .look_up(
                                            "cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_BYTES",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(" bytes) or the remaining walk budget");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                    ]));
                }
                return Ok(Val::tuple([Val::None, Val::None]));
            }
        }
        Ok(Val::tuple([script_text.clone(), Val::None]))
    })
}

/// `cron.lifecycle_guard:_unsafe_read_refuses`
fn unsafe_read_refuses(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let budget = locals.take("budget");
        let failed_before = locals.take("failed_before");
        let executed = locals.take("executed");
        Ok({
            let first_1 = executed.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    ordered(
                        world,
                        &world.get(&budget, "failed_reads").await?,
                        &failed_before,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                )
            }
        })
    })
}

/// `cron.lifecycle_guard:_scan_written_bodies`
fn scan_written_bodies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut bodies = locals.take("bodies");
        let recurse = locals.take("recurse");
        let cwd = locals.take("cwd");
        let executed = locals.take("executed");
        bodies = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([call(
                        world,
                        "builtins:filter",
                        Args::new([Val::None, bodies.clone()]),
                    )
                    .await?]),
                )
                .await?]),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &bodies).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let body = thing_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &recurse,
                                "__call__",
                                Args::new([body.clone(), cwd.clone(), executed.clone()])
                                    .with("charge", Val::Bool(false)),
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
        } {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_5 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:len", Args::new([bodies.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            );
            if world.is_true(&first_5).await? {
                world
                    .call(
                        &recurse,
                        "__call__",
                        Args::new([
                            world
                                .call(&text(""), "join", Args::new([bodies.clone()]))
                                .await?,
                            cwd.clone(),
                            executed.clone(),
                        ]),
                    )
                    .await?
            } else {
                first_5
            }
        })
    })
}

/// `cron.lifecycle_guard:_contains_unsafe_gateway_action`
fn contains_unsafe_gateway_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let cwd = locals.shared("cwd");
        let depth = locals.shared("depth");
        let visited = locals.shared("visited");
        let budget = locals.shared("budget");
        let read_remote_script = locals.shared("read_remote_script");
        let executed = locals.take("executed");
        let written = locals.shared("written");
        let charge = locals.take("charge");
        let gateway_pid = locals.shared("gateway_pid");
        let soft_refs = locals.take("soft_refs");
        let mut rescan = locals.take("rescan");
        if !(world
            .is_true(
                &world
                    .call(
                        &budget.get(),
                        "charge_text",
                        Args::new([command.clone()])
                            .with("written_body", Val::Bool(!world.is_true(&charge).await?))
                            .with("rescan", rescan.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(if world.is_true(&executed).await? {
                call(
                    world,
                    "cron.lifecycle_guard:_budget_exhausted",
                    Args::new([budget.get(), text("text"), depth.get()]),
                )
                .await?
            } else {
                Val::Bool(false)
            });
        }
        written.set(
            call(
                world,
                "cron.lifecycle_guard:_collect_heredoc_written_scripts",
                Args::new([command.clone(), cwd.get(), written.get()]),
            )
            .await?,
        );
        let recurse = Shared::of(world.closure(
            "cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.recurse",
            &[],
            contains_unsafe_gateway_action_recurse,
            vec![
                Param {
                    name: "text",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "cwd",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "executed",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "charge",
                    kind: "",
                    default: Some(Val::Bool(true)),
                },
                Param {
                    name: "soft_refs",
                    kind: "",
                    default: Some(Val::Bool(false)),
                },
                Param {
                    name: "rescan",
                    kind: "",
                    default: Some(Val::Bool(false)),
                },
            ],
            &[
                ("budget", &budget),
                ("depth", &depth),
                ("gateway_pid", &gateway_pid),
                ("read_remote_script", &read_remote_script),
                ("visited", &visited),
                ("written", &written),
            ],
        ));
        if world.is_true(&call(world, "cron.lifecycle_guard:_direct_lifecycle_scan", Args::new([command.clone()])).await?).await? || (world.is_true(&executed).await? && !gateway_pid.get().is_none() && world.is_true(&call(world, "cron.lifecycle_guard:_targets_gateway_pid", Args::new([command.clone(), gateway_pid.get()]).with("depth", depth.get()).with("rescan", world.closure("cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.<lambda>", &[], contains_unsafe_gateway_action_lambda, vec![Param { name: "text", kind: "", default: None }], &[("cwd", &cwd), ("recurse", &recurse)]))).await?).await?) {
return Ok(Val::Bool(true));
}
        if ordered(
            world,
            &depth.get(),
            &world
                .look_up("cron.lifecycle_guard:_MAX_REFERENCED_SCRIPT_DEPTH")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(executed.clone());
        }
        let strip_inert_heredoc_bodies = world
            .look_up("approval.detection.shell_heredoc:strip_inert_heredoc_bodies")
            .await?;
        let walk_command = world
            .call(
                &strip_inert_heredoc_bodies,
                "__call__",
                Args::new([command.clone()]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_iter_shell_command_payloads",
                Args::new([walk_command.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let payload = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &recurse.get(),
                            "__call__",
                            Args::new([payload.clone(), cwd.get(), executed.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        let mut need = Val::None;
        let mut stop = Val::None;
        let mut as_shell = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "cron.lifecycle_guard:_walk_candidates",
                Args::new([
                    command.clone(),
                    walk_command.clone(),
                    cwd.get(),
                    {
                        let first_9 = executed.clone();
                        if world.is_true(&first_9).await? {
                            Val::Bool(!world.is_true(&soft_refs).await?)
                        } else {
                            first_9
                        }
                    },
                    soft_refs.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7, part_8] = unpack(world, &thing_4).await?;
            let script_path = part_5;
            let candidate_executed = part_6;
            let by_shell = part_7;
            let soft = part_8;
            let resolved = call(
                world,
                "cron.lifecycle_guard:_resolve_lenient",
                Args::new([script_path.clone()]),
            )
            .await?;
            let body_run = {
                let first_15 = candidate_executed.clone();
                if world.is_true(&first_15).await? {
                    first_15
                } else {
                    {
                        let first_14 = soft.clone();
                        if world.is_true(&first_14).await? {
                            Val::Bool({
                                let mut found_10 = false;
                                let mut each_12 = Each::of(
                                    world,
                                    &world
                                        .call(
                                            &written.get(),
                                            "get",
                                            Args::new([resolved.clone(), list(vec![])]),
                                        )
                                        .await?,
                                )
                                .await?;
                                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                                    let body = thing_13;
                                    if world
                                        .is_true(
                                            &call(
                                                world,
                                                "cron.lifecycle_guard:_soft_target_is_shell",
                                                Args::new([resolved.clone(), body.clone()])
                                                    .with("written", Val::Bool(true)),
                                            )
                                            .await?,
                                        )
                                        .await?
                                    {
                                        found_10 = true;
                                        break 'search_11;
                                    }
                                }
                                found_10
                            })
                        } else {
                            first_14
                        }
                    }
                }
            };
            let bodies = call(
                world,
                "cron.lifecycle_guard:_pending_written_bodies",
                Args::new([
                    written.get(),
                    world.get(&budget.get(), "body_levels").await?,
                    resolved.clone(),
                    call(world, "builtins:int", Args::new([body_run.clone()])).await?,
                ]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_scan_written_bodies",
                        Args::new([bodies.clone(), recurse.get(), cwd.get(), body_run.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
            if world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_on_cloud_path",
                        Args::new([script_path.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                if world.is_true(&candidate_executed).await? {
                    return call(
                        world,
                        "cron.lifecycle_guard:_refuse_unreadable",
                        Args::new([budget.get(), script_path.clone(), {
                            let mut shown_16 = String::new();
                            shown_16.push_str("`");
                            shown_16 += &shown(world, &script_path, ' ', "").await?;
                            shown_16.push_str("` ");
                            shown_16 += &shown(
                                world,
                                &item(
                                    world,
                                    &world
                                        .look_up("cron.lifecycle_guard:_READER_REASONS")
                                        .await?,
                                    &world
                                        .get(
                                            &world
                                                .look_up("cron.lifecycle_guard:script_reader")
                                                .await?,
                                            "REASON_CLOUD",
                                        )
                                        .await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_16)
                        }]),
                    )
                    .await;
                }
                continue;
            }
            if world.is_true(&candidate_executed).await? {
                need = if world.is_true(&by_shell).await? {
                    world
                        .look_up("cron.lifecycle_guard:_CHECKED_AS_SHELL")
                        .await?
                } else {
                    world
                        .look_up("cron.lifecycle_guard:_CHECKED_AS_RUN")
                        .await?
                };
            } else {
                need = if world.is_true(&soft).await? {
                    world
                        .look_up("cron.lifecycle_guard:_CHECKED_AS_SOFT")
                        .await?
                } else {
                    world
                        .look_up("cron.lifecycle_guard:_CHECKED_AS_MENTION")
                        .await?
                };
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "cron.lifecycle_guard:_claim_visit",
                        Args::new([visited.get(), resolved.clone(), need.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let mut script_text = world
                .call(
                    &world.get(&budget.get(), "read_texts").await?,
                    "get",
                    Args::new([resolved.clone()]),
                )
                .await?;
            rescan = Val::Bool(!script_text.is_none());
            if !world.is_true(&rescan).await? {
                let [part_17, part_18] = unpack(
                    world,
                    &call(
                        world,
                        "cron.lifecycle_guard:_read_walk_candidate",
                        Args::new([
                            script_path.clone(),
                            candidate_executed.clone(),
                            budget.get(),
                            read_remote_script.get(),
                            depth.get(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                script_text = part_17;
                stop = part_18;
                if !stop.is_none() {
                    if world.is_true(&stop).await? {
                        return Ok(Val::Bool(true));
                    }
                    break;
                }
                if !world.is_true(&script_text).await? {
                    continue;
                }
                let new_19 = script_text.clone();
                put_item(
                    world,
                    &world.get(&budget.get(), "read_texts").await?,
                    &resolved,
                    new_19,
                )
                .await?;
            }
            if world.is_true(&by_shell).await? {
                as_shell = Val::Bool(true);
            } else if world.is_true(&soft).await? {
                as_shell = call(
                    world,
                    "cron.lifecycle_guard:_soft_target_is_shell",
                    Args::new([resolved.clone(), script_text.clone()]),
                )
                .await?;
            } else {
                as_shell = call(
                    world,
                    "cron.lifecycle_guard:_interpreter_is_shell",
                    Args::new([script_text.clone()]),
                )
                .await?;
            }
            let run = {
                let first_21 = candidate_executed.clone();
                if world.is_true(&first_21).await? {
                    first_21
                } else {
                    {
                        let first_20 = soft.clone();
                        if world.is_true(&first_20).await? {
                            as_shell.clone()
                        } else {
                            first_20
                        }
                    }
                }
            };
            if world.is_true(&run).await? && world.is_true(&as_shell).await? {
                let new_22 = world
                    .look_up("cron.lifecycle_guard:_CHECKED_AS_SHELL")
                    .await?;
                put_item(world, &visited.get(), &resolved, new_22).await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &recurse.get(),
                            "__call__",
                            Args::new([
                                script_text.clone(),
                                {
                                    let first_23 = call(
                                        world,
                                        "cron.lifecycle_guard:_resolve_script_directory",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([resolved.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?;
                                    if world.is_true(&first_23).await? {
                                        first_23
                                    } else {
                                        cwd.get()
                                    }
                                },
                                run.clone(),
                            ])
                            .with("rescan", rescan.clone())
                            .with("soft_refs", {
                                let first_24 = {
                                    let first_25 = candidate_executed.clone();
                                    if world.is_true(&first_25).await? {
                                        first_25
                                    } else {
                                        soft.clone()
                                    }
                                };
                                if world.is_true(&first_24).await? {
                                    Val::Bool(!world.is_true(&as_shell).await?)
                                } else {
                                    first_24
                                }
                            }),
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

/// `cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.recurse`
fn contains_unsafe_gateway_action_recurse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let cwd = locals.take("cwd");
        let executed = locals.take("executed");
        let charge = locals.take("charge");
        let soft_refs = locals.take("soft_refs");
        let rescan = locals.take("rescan");
        let budget = locals.shared("budget");
        let depth = locals.shared("depth");
        let gateway_pid = locals.shared("gateway_pid");
        let read_remote_script = locals.shared("read_remote_script");
        let visited = locals.shared("visited");
        let written = locals.shared("written");
        call(
            world,
            "cron.lifecycle_guard:_contains_unsafe_gateway_action",
            Args::new([text_.clone()])
                .with("cwd", cwd.clone())
                .with(
                    "depth",
                    op(world, Op::Add, &depth.get(), &Val::Int(1)).await?,
                )
                .with("visited", visited.get())
                .with("budget", budget.get())
                .with("read_remote_script", read_remote_script.get())
                .with("executed", executed.clone())
                .with("written", written.get())
                .with("charge", charge.clone())
                .with("gateway_pid", gateway_pid.get())
                .with("soft_refs", soft_refs.clone())
                .with("rescan", rescan.clone()),
        )
        .await
    })
}

/// `cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.<lambda>`
fn contains_unsafe_gateway_action_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let cwd = locals.shared("cwd");
        let recurse = locals.shared("recurse");
        Ok(world
            .call(
                &recurse.get(),
                "__call__",
                Args::new([text_.clone(), cwd.get(), Val::Bool(true)]),
            )
            .await?)
    })
}

/// `cron.lifecycle_guard:scan_gateway_lifecycle`
fn scan_gateway_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let cwd = locals.take("cwd");
        let read_remote_script = locals.take("read_remote_script");
        let gateway_pid = locals.take("gateway_pid");
        let budget = call(
            world,
            "cron.lifecycle_guard:_LifecycleScanBudget",
            Args::default(),
        )
        .await?;
        let mut done_1 = block(async {
            let unsafe_ = call(
                world,
                "cron.lifecycle_guard:_contains_unsafe_gateway_action",
                Args::new([command.clone()])
                    .with("cwd", cwd.clone())
                    .with("depth", Val::Int(0))
                    .with("visited", NewDict::default().done())
                    .with("budget", budget.clone())
                    .with("read_remote_script", read_remote_script.clone())
                    .with("gateway_pid", gateway_pid.clone()),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                unsafe_.clone(),
                if world.is_true(&unsafe_).await? {
                    world.get(&budget, "refusal").await?
                } else {
                    Val::None
                },
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("cron.lifecycle_guard:logger").await?, "warning", Args::new([text("lifecycle guard referenced-script walk failed; falling back to direct-scan verdict")]).with("exc_info", error_2.clone())).await?;
let mut done_3 = block(async {
return Ok(Flow::Return(Val::tuple([{ let first_5 = call(world, "cron.lifecycle_guard:_direct_lifecycle_scan", Args::new([command.clone()])).await?;
if world.is_true(&first_5).await? { first_5 } else { { let first_4 = Val::Bool(!gateway_pid.is_none());
if world.is_true(&first_4).await? { call(world, "cron.lifecycle_guard:_targets_gateway_pid", Args::new([command.clone(), gateway_pid.clone()])).await? } else { first_4 } } } }, Val::None])));
}).await;
if let Err(error_6) = &done_3 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
done_3 = block(async {
return Ok(Flow::Return(Val::tuple([{ let first_7 = call(world, "cron.lifecycle_guard:contains_gateway_lifecycle_command", Args::new([command.clone()])).await?;
if world.is_true(&first_7).await? { first_7 } else { call(world, "cron.lifecycle_guard:contains_launchctl_submit_command", Args::new([command.clone()])).await? } }, Val::None])));
}).await;
}
}
match done_3? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.lifecycle_guard:check_gateway_lifecycle`
fn check_gateway_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        let script = locals.take("script");
        let mut combined = {
            let first_1 = prompt.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let mut python_script = Val::Bool(false);
        let mut refusal = Val::None;
        if world.is_true(&script).await? {
            let resolved_script = call(
                world,
                "cron.lifecycle_guard:_resolve_script_path",
                Args::new([script.clone()]),
            )
            .await?;
            if !resolved_script.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.lifecycle_guard:_on_cloud_path",
                            Args::new([resolved_script.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Err(raised(world, &call(world, "cron.lifecycle_guard:GatewayLifecycleBlocked", Args::new([text("Blocked: the cron script lives on a cloud-synced path (iCloud Drive / ~/Library/CloudStorage). Opening an evicted FileProvider placeholder can hang the guard's preflight scan indefinitely, so it is refused without being read. Move the script to a local, non-cloud path (e.g. ~/.hermes/scripts/) and recreate the job.")])).await?).await);
            }
            python_script = Val::Bool(
                !resolved_script.is_none()
                    && (equal(
                        world,
                        &world.get(&resolved_script, "suffix").await?,
                        &text(".py"),
                    )
                    .await?),
            );
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:_read_script_for_scanning",
                    Args::new([script.clone()]),
                )
                .await?,
            )
            .await?;
            let script_text = part_2;
            refusal = part_3;
            if world.is_true(&script_text).await? {
                combined = {
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &combined, ' ', "").await?;
                    shown_4.push_str("\n");
                    shown_4 += &shown(world, &script_text, ' ', "").await?;
                    Val::from(shown_4)
                };
            }
        }
        let mut unsafe_ = Val::None;
        if world.is_true(&refusal).await? {
            unsafe_ = Val::Bool(true);
        } else if world.is_true(&python_script).await? {
            let budget = call(
                world,
                "cron.lifecycle_guard:_LifecycleScanBudget",
                Args::default(),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&budget, "charge_text", Args::new([combined.clone()]))
                        .await?,
                )
                .await?)
            {
                unsafe_ = call(
                    world,
                    "cron.lifecycle_guard:_budget_exhausted",
                    Args::new([budget.clone(), text("text"), Val::Int(0)]),
                )
                .await?;
                refusal = world.get(&budget, "refusal").await?;
            } else {
                unsafe_ = call(
                    world,
                    "cron.lifecycle_guard:_lifecycle_command_scan_with_data_exemption",
                    Args::new([combined.clone()]),
                )
                .await?;
            }
        } else {
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "cron.lifecycle_guard:scan_gateway_lifecycle",
                    Args::new([combined.clone()]).with(
                        "cwd",
                        if world.is_true(&script).await? {
                            call(
                                world,
                                "cron.lifecycle_guard:_resolve_script_directory",
                                Args::new([script.clone()]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    ),
                )
                .await?,
            )
            .await?;
            unsafe_ = part_5;
            refusal = part_6;
        }
        if world.is_true(&unsafe_).await? && world.is_true(&refusal).await? {
            return Err(raised(world, &call(world, "cron.lifecycle_guard:GatewayLifecycleBlocked", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Blocked: the lifecycle guard could not scan this cron job or referenced script: ");
shown_7 += &shown(world, &refusal, ' ', "").await?;
shown_7.push_str(". Nothing in the job is known to contain a gateway lifecycle command, but a script the job executes must be scannable (a regular text file under 1 MiB) before it can run.");
Val::from(shown_7) }])).await?).await);
        }
        if world.is_true(&unsafe_).await? {
            return Err(raised(world, &call(world, "cron.lifecycle_guard:GatewayLifecycleBlocked", Args::new([text("Blocked: cron job contains a gateway lifecycle command or persistent launchctl submit operation. This is blocked to prevent agent-driven SIGTERM-respawn loops under launchd/systemd supervision (#30719). Run `hermes gateway restart` from a shell outside the running gateway instead.")])).await?).await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.lifecycle_guard:_is_interpreter_image",
        is_interpreter_image
    ),
    code!(
        "cron.lifecycle_guard:_pattern_reaches_host_interpreter",
        pattern_reaches_host_interpreter
    ),
    code!(
        "cron.lifecycle_guard:_killer_targets_host_interpreter",
        killer_targets_host_interpreter
    ),
    code!(
        "cron.lifecycle_guard:_segment_names_host_interpreter",
        segment_names_host_interpreter
    ),
    code!(
        "cron.lifecycle_guard:contains_host_interpreter_kill",
        contains_host_interpreter_kill
    ),
    code!(
        "cron.lifecycle_guard:_current_profile_name",
        current_profile_name
    ),
    code!(
        "cron.lifecycle_guard:_named_profile_is_current",
        named_profile_is_current
    ),
    code!(
        "cron.lifecycle_guard:_contains_launchctl_gateway_lifecycle",
        contains_launchctl_gateway_lifecycle
    ),
    code!(
        "cron.lifecycle_guard:contains_gateway_lifecycle_command",
        contains_gateway_lifecycle_command
    ),
    code!(
        "cron.lifecycle_guard:_LifecycleScanBudget.__init__",
        lifecycle_scan_budget_init
    ),
    code!(
        "cron.lifecycle_guard:_LifecycleScanBudget.charge_text",
        lifecycle_scan_budget_charge_text
    ),
    code!(
        "cron.lifecycle_guard:_LifecycleScanBudget.charge_path",
        lifecycle_scan_budget_charge_path
    ),
    code!(
        "cron.lifecycle_guard:_LifecycleScanBudget.charge_remote_read",
        lifecycle_scan_budget_charge_remote_read
    ),
    code!("cron.lifecycle_guard:_capped_read_limit", capped_read_limit),
    code!("cron.lifecycle_guard:_budget_exhausted", budget_exhausted),
    code!("cron.lifecycle_guard:_refuse_unreadable", refuse_unreadable),
    code!(
        "cron.lifecycle_guard:_split_logical_lines",
        split_logical_lines
    ),
    code!("cron.lifecycle_guard:_shlex_tokens", shlex_tokens),
    code!("cron.lifecycle_guard:_split_segments", split_segments),
    code!(
        "cron.lifecycle_guard:_iter_command_segments",
        iter_command_segments
    ),
    code!("cron.lifecycle_guard:_executable_name", executable_name),
    code!(
        "cron.lifecycle_guard:_peel_transparent_prefixes",
        peel_transparent_prefixes
    ),
    code!(
        "cron.lifecycle_guard:_command_token_index",
        command_token_index
    ),
    code!(
        "cron.lifecycle_guard:_executed_command_index",
        executed_command_index
    ),
    code!(
        "cron.lifecycle_guard:contains_launchctl_submit_command",
        contains_launchctl_submit_command
    ),
    code!(
        "cron.lifecycle_guard:_mask_data_sink_arguments",
        mask_data_sink_arguments
    ),
    code!(
        "cron.lifecycle_guard:_lifecycle_command_scan_with_data_exemption",
        lifecycle_command_scan_with_data_exemption
    ),
    code!(
        "cron.lifecycle_guard:_is_nonlethal_signal",
        is_nonlethal_signal
    ),
    code!(
        "cron.lifecycle_guard:_is_nonlethal_signal_option",
        is_nonlethal_signal_option
    ),
    code!("cron.lifecycle_guard:_is_pid_operand", is_pid_operand),
    code!("cron.lifecycle_guard:_kill_targets_pid", kill_targets_pid),
    code!("cron.lifecycle_guard:_preview_words", preview_words),
    code!(
        "cron.lifecycle_guard:_is_stop_process_whatif_preview",
        is_stop_process_whatif_preview
    ),
    code!(
        "cron.lifecycle_guard:_windows_killer_targets_pid",
        windows_killer_targets_pid
    ),
    code!(
        "cron.lifecycle_guard:_string_runner_payload",
        string_runner_payload
    ),
    code!(
        "cron.lifecycle_guard:_targets_gateway_pid",
        targets_gateway_pid
    ),
    code!(
        "cron.lifecycle_guard:_targets_gateway_pid.<locals>.<lambda>",
        targets_gateway_pid_lambda
    ),
    code!(
        "cron.lifecycle_guard:_direct_lifecycle_scan",
        direct_lifecycle_scan
    ),
    code!("cron.lifecycle_guard:_resolve_lenient", resolve_lenient),
    code!(
        "cron.lifecycle_guard:_is_cloud_placeholder_path",
        is_cloud_placeholder_path
    ),
    code!("cron.lifecycle_guard:_on_cloud_path", on_cloud_path),
    code!(
        "cron.lifecycle_guard:_expand_candidate_path",
        expand_candidate_path
    ),
    code!(
        "cron.lifecycle_guard:_resolved_or_nothing",
        resolved_or_nothing
    ),
    code!(
        "cron.lifecycle_guard:_resolve_script_path",
        resolve_script_path
    ),
    code!(
        "cron.lifecycle_guard:_resolve_script_directory",
        resolve_script_directory
    ),
    code!(
        "cron.lifecycle_guard:_iter_option_values",
        iter_option_values
    ),
    code!("cron.lifecycle_guard:_references_at", references_at),
    code!(
        "cron.lifecycle_guard:_iter_referenced_shell_scripts",
        iter_referenced_shell_scripts
    ),
    code!(
        "cron.lifecycle_guard:_iter_shell_command_payloads",
        iter_shell_command_payloads
    ),
    code!(
        "cron.lifecycle_guard:_interpreter_is_shell",
        interpreter_is_shell
    ),
    code!("cron.lifecycle_guard:_env_interpreter", env_interpreter),
    code!(
        "cron.lifecycle_guard:_soft_target_is_shell",
        soft_target_is_shell
    ),
    code!(
        "cron.lifecycle_guard:_heredoc_write_targets",
        heredoc_write_targets
    ),
    code!(
        "cron.lifecycle_guard:_collect_heredoc_written_scripts",
        collect_heredoc_written_scripts
    ),
    code!("cron.lifecycle_guard:_walk_candidates", walk_candidates),
    code!("cron.lifecycle_guard:_claim_visit", claim_visit),
    code!(
        "cron.lifecycle_guard:_pending_written_bodies",
        pending_written_bodies
    ),
    code!("cron.lifecycle_guard:_reader_argv", reader_argv),
    code!(
        "cron.lifecycle_guard:_read_referenced_script_checked",
        read_referenced_script_checked
    ),
    code!("cron.lifecycle_guard:_reader_failed", reader_failed),
    code!(
        "cron.lifecycle_guard:_read_referenced_script_isolated",
        read_referenced_script_isolated
    ),
    code!(
        "cron.lifecycle_guard:_sanitize_remote_script_text",
        sanitize_remote_script_text
    ),
    code!(
        "cron.lifecycle_guard:_read_script_for_scanning",
        read_script_for_scanning
    ),
    code!(
        "cron.lifecycle_guard:_read_walk_candidate",
        read_walk_candidate
    ),
    code!(
        "cron.lifecycle_guard:_unsafe_read_refuses",
        unsafe_read_refuses
    ),
    code!(
        "cron.lifecycle_guard:_scan_written_bodies",
        scan_written_bodies
    ),
    code!(
        "cron.lifecycle_guard:_contains_unsafe_gateway_action",
        contains_unsafe_gateway_action
    ),
    code!(
        "cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.recurse",
        contains_unsafe_gateway_action_recurse
    ),
    code!(
        "cron.lifecycle_guard:_contains_unsafe_gateway_action.<locals>.<lambda>",
        contains_unsafe_gateway_action_lambda
    ),
    code!(
        "cron.lifecycle_guard:scan_gateway_lifecycle",
        scan_gateway_lifecycle
    ),
    code!(
        "cron.lifecycle_guard:check_gateway_lifecycle",
        check_gateway_lifecycle
    ),
];
