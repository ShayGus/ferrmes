//! `hermes_cli.terminal_notify` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.terminal_notify:write_tty`
fn write_tty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seq = locals.take("seq");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([text("/dev/tty"), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let tty = entered_4;
                world.call(&tty, "write", Args::new([seq.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::None));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_6 = block(async {
            call(world, "sys:stdout.write", Args::new([seq.clone()])).await?;
            call(world, "sys:stdout.flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.terminal_notify:osc9`
fn osc9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\u{1b}]9;");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.terminal_notify:_C0_AND_DEL")
                            .await?,
                        "sub",
                        Args::new([text(""), body.clone()]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\u{7}");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.terminal_notify:program_status_sequence`
fn program_status_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let mut kind = locals.take("kind");
        let message = locals.take("message");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.terminal_notify:_PROGRAM_STATES")
                .await?,
            &state,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unsupported program status state: ");
                        shown_1 += &shown(world, &state, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if (!equal(world, &state, &text("blocked")).await?)
            || (!contains(
                world,
                &world
                    .look_up("hermes_cli.terminal_notify:_PROGRAM_KINDS")
                    .await?,
                &kind,
            )
            .await?)
        {
            kind = text("");
        }
        let pairs = list(vec![
            {
                let mut shown_2 = String::new();
                shown_2.push_str("state=");
                shown_2 += &shown(world, &state, ' ', "").await?;
                Val::from(shown_2)
            },
            text("app=hermes"),
        ]);
        if world.is_true(&kind).await? {
            world
                .call(
                    &pairs,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("kind=");
                        shown_3 += &shown(world, &kind, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        let mut clean_message = world
            .call(
                &text(" "),
                "join",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.terminal_notify:_PROGRAM_MSG_CONTROLS")
                                    .await?,
                                "sub",
                                Args::new([text(" "), message.clone()]),
                            )
                            .await?,
                        "split",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        if world.is_true(&clean_message).await? {
            let message_bytes = item(
                world,
                &world
                    .call(&clean_message, "encode", Args::new([text("utf-8")]))
                    .await?,
                &slice(
                    world,
                    Val::None,
                    world
                        .look_up("hermes_cli.terminal_notify:_PROGRAM_MESSAGE_LIMIT")
                        .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            clean_message = world
                .call(
                    &message_bytes,
                    "decode",
                    Args::new([text("utf-8"), text("ignore")]),
                )
                .await?;
            let encoded = world
                .call(
                    &call(
                        world,
                        "hermes_cli.terminal_notify:b64encode",
                        Args::new([world
                            .call(&clean_message, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
            world
                .call(
                    &pairs,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("msg=");
                        shown_4 += &shown(world, &encoded, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("\u{1b}]7501;");
            shown_5 += &shown(
                world,
                &world
                    .call(&text(":"), "join", Args::new([pairs.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("\u{1b}\\");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.terminal_notify:program_status_clear_sequence`
fn program_status_clear_sequence(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("\u{1b}]7501;state=clear\u{1b}\\")) })
}

/// `hermes_cli.terminal_notify:restore_osc7577_token`
fn restore_osc7577_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("hermes_cli.terminal_notify:_claimed_osc7577_token")
            .await?
            .is_none()
        {
            let new_1 = world
                .look_up("hermes_cli.terminal_notify:_claimed_osc7577_token")
                .await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("OSC7577_TOKEN"),
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.terminal_notify:osc7577_token`
fn osc7577_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let mut token = Val::None;
        if !env.is_none() {
            token = world
                .call(&env, "get", Args::new([text("OSC7577_TOKEN")]))
                .await?;
        } else {
            token = {
                let first_1 =
                    call(world, "os:environ.get", Args::new([text("OSC7577_TOKEN")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .look_up("hermes_cli.terminal_notify:_claimed_osc7577_token")
                        .await?
                }
            };
        }
        if !(world
            .is_instance(&token, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_OSC7577_TOKEN_RE")
                                .await?,
                            "fullmatch",
                            Args::new([token.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        Ok(token.clone())
    })
}

/// `hermes_cli.terminal_notify:_is_valid_osc7577_abs_path`
fn is_valid_osc7577_abs_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_instance(&path, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&path).await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_OSC7577_CONTROLS_RE")
                                .await?,
                            "search",
                            Args::new([path.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = world
                .call(
                    &path,
                    "startswith",
                    Args::new([Val::tuple([text("/"), text("\\\\")])]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    !world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_OSC7577_WIN_DRIVE_RE")
                                .await?,
                            "match",
                            Args::new([path.clone()]),
                        )
                        .await?
                        .is_none(),
                )
            }
        })
    })
}

/// `hermes_cli.terminal_notify:_is_valid_osc7577_argv0`
fn is_valid_osc7577_argv0(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let arg = locals.take("arg");
        if !(world
            .is_instance(&arg, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&arg).await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_OSC7577_CONTROLS_RE")
                                .await?,
                            "search",
                            Args::new([arg.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.terminal_notify:_is_valid_osc7577_abs_path",
                Args::new([arg.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (!contains(world, &arg, &text("/")).await?)
                        && (!contains(world, &arg, &text("\\")).await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(&arg, "startswith", Args::new([text("-")]))
                                    .await?,
                            )
                            .await?),
                )
            }
        })
    })
}

/// `hermes_cli.terminal_notify:_resolve_osc7577_params`
fn resolve_osc7577_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let pid = locals.take("pid");
        let now = locals.take("now");
        let resolved_token = if token.is_none() {
            call(
                world,
                "hermes_cli.terminal_notify:osc7577_token",
                Args::default(),
            )
            .await?
        } else {
            token.clone()
        };
        if !(world
            .is_instance(&resolved_token, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_OSC7577_TOKEN_RE")
                                .await?,
                            "fullmatch",
                            Args::new([resolved_token.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("missing or invalid OSC7577_TOKEN")]),
                )
                .await?,
            )
            .await);
        }
        let resolved_pid = if pid.is_none() {
            call(world, "os:getpid", Args::default()).await?
        } else {
            pid.clone()
        };
        let resolved_time = if now.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?
        } else {
            now.clone()
        };
        if world
            .is_instance(&resolved_pid, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&resolved_pid, &world.name("builtins:int")?)
                .await?)
            || (ordered(
                world,
                &resolved_pid,
                &Val::Int(1),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid OSC 7577 pid")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_instance(&resolved_time, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&resolved_time, &world.name("builtins:int")?)
                .await?)
            || (ordered(
                world,
                &resolved_time,
                &Val::Int(1),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid OSC 7577 time")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            resolved_token.clone(),
            resolved_pid.clone(),
            resolved_time.clone(),
        ]))
    })
}

/// `hermes_cli.terminal_notify:_finalize_osc7577`
fn finalize_osc7577(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let resolved_token = locals.take("resolved_token");
        let mac = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &{
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &body, ' ', "").await?;
                                shown_1.push_str(":");
                                shown_1 += &shown(world, &resolved_token, ' ', "").await?;
                                Val::from(shown_1)
                            },
                            "encode",
                            Args::new([text("ascii")]),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        let seq = {
            let mut shown_2 = String::new();
            shown_2.push_str("\u{1b}]7577;");
            shown_2 += &shown(world, &body, ' ', "").await?;
            shown_2.push_str(":mac=");
            shown_2 += &shown(world, &mac, ' ', "").await?;
            shown_2.push_str("\u{1b}\\");
            Val::from(shown_2)
        };
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&seq, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?,
            &world
                .look_up("hermes_cli.terminal_notify:_OSC7577_MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("OSC 7577 sequence exceeds 2048 bytes")]),
                )
                .await?,
            )
            .await);
        }
        Ok(seq.clone())
    })
}

/// `hermes_cli.terminal_notify:program_resume_sequence`
fn program_resume_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let token = locals.take("token");
        let pid = locals.take("pid");
        let now = locals.take("now");
        let cwd = locals.take("cwd");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.terminal_notify:_resolve_osc7577_params",
                Args::new([token.clone(), pid.clone(), now.clone()]),
            )
            .await?,
        )
        .await?;
        let resolved_token = part_1;
        let resolved_pid = part_2;
        let resolved_time = part_3;
        if world
            .is_instance(
                &argv,
                &Val::tuple([world.name("builtins:str")?, world.name("builtins:bytes")?]),
            )
            .await?
            || !(world
                .is_instance(
                    &argv,
                    &world.look_up("hermes_cli.terminal_notify:Sequence").await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("argv must be a sequence of strings")]),
                )
                .await?,
            )
            .await);
        }
        if !('compare: {
            let side_6 = Val::Int(1);
            let side_4 = call(world, "builtins:len", Args::new([argv.clone()])).await?;
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = world
                .look_up("hermes_cli.terminal_notify:_OSC7577_MAX_ARGV")
                .await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("OSC 7577 argv must contain between 1 and 64 elements")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let idx = part_9;
            let arg = part_10;
            if !(world
                .is_instance(&arg, &world.name("builtins:str")?)
                .await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.terminal_notify:_OSC7577_CONTROLS_RE")
                                    .await?,
                                "search",
                                Args::new([arg.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "OSC 7577 argv element contains unsupported control characters",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            if (equal(world, &idx, &Val::Int(0)).await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.terminal_notify:_is_valid_osc7577_argv0",
                            Args::new([arg.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "OSC 7577 argv[0] must be an absolute path or bare command name",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let argv_b64 = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &argv).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let arg_2 = thing_13;
                        all_11.push(
                            world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.terminal_notify:b64encode",
                                        Args::new([world
                                            .call(&arg_2, "encode", Args::new([text("utf-8")]))
                                            .await?]),
                                    )
                                    .await?,
                                    "decode",
                                    Args::new([text("ascii")]),
                                )
                                .await?,
                        );
                    }
                    all_11
                })]),
            )
            .await?;
        let mut body = {
            let mut shown_14 = String::new();
            shown_14.push_str("pid=");
            shown_14 += &shown(world, &resolved_pid, ' ', "").await?;
            shown_14.push_str(":time=");
            shown_14 += &shown(world, &resolved_time, ' ', "").await?;
            shown_14.push_str(":argv=");
            shown_14 += &shown(world, &argv_b64, ' ', "").await?;
            Val::from(shown_14)
        };
        if !cwd.is_none() {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.terminal_notify:_is_valid_osc7577_abs_path",
                        Args::new([cwd.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "OSC 7577 cwd must be an absolute path without control characters",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            let cwd_b64 = world
                .call(
                    &call(
                        world,
                        "hermes_cli.terminal_notify:b64encode",
                        Args::new([world
                            .call(&cwd, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
            body = {
                let mut shown_15 = String::new();
                shown_15 += &shown(world, &body, ' ', "").await?;
                shown_15.push_str(":cwd=");
                shown_15 += &shown(world, &cwd_b64, ' ', "").await?;
                Val::from(shown_15)
            };
        }
        call(
            world,
            "hermes_cli.terminal_notify:_finalize_osc7577",
            Args::new([body.clone(), resolved_token.clone()]),
        )
        .await
    })
}

/// `hermes_cli.terminal_notify:program_resume_clear_sequence`
fn program_resume_clear_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let pid = locals.take("pid");
        let now = locals.take("now");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.terminal_notify:_resolve_osc7577_params",
                Args::new([token.clone(), pid.clone(), now.clone()]),
            )
            .await?,
        )
        .await?;
        let resolved_token = part_1;
        let resolved_pid = part_2;
        let resolved_time = part_3;
        let body = {
            let mut shown_4 = String::new();
            shown_4.push_str("pid=");
            shown_4 += &shown(world, &resolved_pid, ' ', "").await?;
            shown_4.push_str(":time=");
            shown_4 += &shown(world, &resolved_time, ' ', "").await?;
            shown_4.push_str(":clear=1");
            Val::from(shown_4)
        };
        call(
            world,
            "hermes_cli.terminal_notify:_finalize_osc7577",
            Args::new([body.clone(), resolved_token.clone()]),
        )
        .await
    })
}

/// `hermes_cli.terminal_notify:warp_supported`
fn warp_supported(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut env = locals.take("env");
        env = if env.is_none() {
            world.look_up("os:environ").await?
        } else {
            env.clone()
        };
        let client = world
            .call(
                &env,
                "get",
                Args::new([text("WARP_CLIENT_VERSION"), text("")]),
            )
            .await?;
        if (!equal(
            world,
            &world
                .call(&env, "get", Args::new([text("TERM_PROGRAM")]))
                .await?,
            &text("WarpTerminal"),
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &env,
                            "get",
                            Args::new([text("WARP_CLI_AGENT_PROTOCOL_VERSION")]),
                        )
                        .await?,
                )
                .await?)
            || !world.is_true(&client).await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !({
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.terminal_notify:_WARP_LAST_BROKEN")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let channel = part_5;
                    let last_broken = part_6;
                    if ((contains(world, &client, &channel).await?)
                        && (ordered(world, &client, &last_broken, std::cmp::Ordering::is_le)
                            .await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }),
        ))
    })
}

/// `hermes_cli.terminal_notify:warp_osc777`
fn warp_osc777(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let detail = locals.take("detail");
        let session_id = locals.take("session_id");
        let mut advertised = Val::None;
        let mut done_1 = block(async {
            advertised = call(
                world,
                "builtins:int",
                Args::new([call(
                    world,
                    "os:environ.get",
                    Args::new([text("WARP_CLI_AGENT_PROTOCOL_VERSION"), text("1")]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    advertised = Val::Int(1);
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
        let cwd = call(world, "os:getcwd", Args::default()).await?;
        let payload = {
            let new_3 = NewDict::default();
            new_3.put(
                text("v"),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        advertised.clone(),
                        world
                            .look_up("hermes_cli.terminal_notify:_WARP_PROTOCOL_VERSION")
                            .await?,
                    ]),
                )
                .await?,
            );
            new_3.put(text("agent"), text("hermes"));
            new_3.put(text("event"), event.clone());
            new_3.put(text("session_id"), session_id.clone());
            new_3.put(text("cwd"), cwd.clone());
            new_3.put(
                text("project"),
                call(world, "posixpath:basename", Args::new([cwd.clone()])).await?,
            );
            new_3.done()
        };
        let new_4 = item(
            world,
            &detail,
            &slice(world, Val::None, Val::Int(200), Val::None).await?,
        )
        .await?;
        put_item(
            world,
            &payload,
            &if equal(world, &event, &text("permission_request")).await? {
                text("summary")
            } else {
                text("response")
            },
            new_4,
        )
        .await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("\u{1b}]777;notify;warp://cli-agent;");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "json:dumps",
                    Args::new([payload.clone()])
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("\u{7}");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.terminal_notify:notification_sequence`
fn notification_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let context = locals.take("context");
        let prompt = locals.take("prompt");
        let session_id = locals.take("session_id");
        let detail = locals.take("detail");
        let mut seq = call(
            world,
            "hermes_cli.terminal_notify:osc9",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Hermes: ");
                shown_1 += &shown(world, &context, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.terminal_notify:warp_supported",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let event = if world.is_true(&prompt).await? {
                text("permission_request")
            } else {
                text("stop")
            };
            seq = change(
                world,
                Op::Add,
                &seq,
                &call(
                    world,
                    "hermes_cli.terminal_notify:warp_osc777",
                    Args::new([
                        event.clone(),
                        {
                            let first_2 = detail.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                context.clone()
                            }
                        },
                        session_id.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        Ok(seq.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.terminal_notify:write_tty", write_tty),
    code!("hermes_cli.terminal_notify:osc9", osc9),
    code!(
        "hermes_cli.terminal_notify:program_status_sequence",
        program_status_sequence
    ),
    code!(
        "hermes_cli.terminal_notify:program_status_clear_sequence",
        program_status_clear_sequence
    ),
    code!(
        "hermes_cli.terminal_notify:restore_osc7577_token",
        restore_osc7577_token
    ),
    code!("hermes_cli.terminal_notify:osc7577_token", osc7577_token),
    code!(
        "hermes_cli.terminal_notify:_is_valid_osc7577_abs_path",
        is_valid_osc7577_abs_path
    ),
    code!(
        "hermes_cli.terminal_notify:_is_valid_osc7577_argv0",
        is_valid_osc7577_argv0
    ),
    code!(
        "hermes_cli.terminal_notify:_resolve_osc7577_params",
        resolve_osc7577_params
    ),
    code!(
        "hermes_cli.terminal_notify:_finalize_osc7577",
        finalize_osc7577
    ),
    code!(
        "hermes_cli.terminal_notify:program_resume_sequence",
        program_resume_sequence
    ),
    code!(
        "hermes_cli.terminal_notify:program_resume_clear_sequence",
        program_resume_clear_sequence
    ),
    code!("hermes_cli.terminal_notify:warp_supported", warp_supported),
    code!("hermes_cli.terminal_notify:warp_osc777", warp_osc777),
    code!(
        "hermes_cli.terminal_notify:notification_sequence",
        notification_sequence
    ),
];
