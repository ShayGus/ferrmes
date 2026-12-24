//! `hermes_cli.gateway_windows` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_windows:_launcher_owned_exit_line`
fn launcher_owned_exit_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let launcher_pid_file = world
            .look_up("hermes_cli.gateway_runtime_service_identity:launcher_pid_file")
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str(
                "If code = 1 And CreateObject(\"Scripting.FileSystemObject\").FileExists(",
            );
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_quote_vbs_string",
                    Args::new([world
                        .call(
                            &launcher_pid_file,
                            "__call__",
                            Args::new([hermes_home.clone()]),
                        )
                        .await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") Then code = 0");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.gateway_windows:_schtasks_encoding`
fn schtasks_encoding(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = call(
                    world,
                    "locale:getpreferredencoding",
                    Args::new([Val::Bool(false)]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("utf-8")
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("utf-8")));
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

/// `hermes_cli.gateway_windows:_windows_console_encodings`
fn windows_console_encodings(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kernel32 = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([world.look_up("ctypes").await?, text("windll"), Val::None]),
                )
                .await?,
                text("kernel32"),
                Val::None,
            ]),
        )
        .await?;
        if kernel32.is_none() {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.gateway_windows:_schtasks_encoding",
                    Args::default(),
                )
                .await?,
            ]));
        }
        let pages = list(vec![]);
        let mut code_page = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("GetConsoleOutputCP"), text("GetOEMCP"), text("GetACP")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let getter = thing_2;
            let mut done_3 = block(async {
                code_page = call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([kernel32.clone(), getter.clone()]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if (ordered(world, &code_page, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (!contains(world, &pages, &{
                    let mut shown_6 = String::new();
                    shown_6.push_str("cp");
                    shown_6 += &shown(world, &code_page, ' ', "").await?;
                    Val::from(shown_6)
                })
                .await?)
            {
                world
                    .call(
                        &pages,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("cp");
                            shown_5 += &shown(world, &code_page, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
        }
        Ok({
            let first_7 = pages.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                list(vec![
                    call(
                        world,
                        "hermes_cli.gateway_windows:_schtasks_encoding",
                        Args::default(),
                    )
                    .await?,
                ])
            }
        })
    })
}

/// `hermes_cli.gateway_windows:_decode_schtasks_output`
fn decode_schtasks_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if contains(
            world,
            &Val::tuple([
                world.look_up("codecs:BOM_UTF16_LE").await?,
                world.look_up("codecs:BOM_UTF16_BE").await?,
            ]),
            &item(
                world,
                &data,
                &slice(world, Val::None, Val::Int(2), Val::None).await?,
            )
            .await?,
        )
        .await?
        {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&data, "decode", Args::new([text("utf-16")]))
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:UnicodeDecodeError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut each_3 = Each::of(
            world,
            &Val::tuple({
                let mut all_5 = Vec::new();
                all_5.push(text("utf-8"));
                all_5.extend(
                    world
                        .items(
                            &call(
                                world,
                                "hermes_cli.gateway_windows:_windows_console_encodings",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_5
            }),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let encoding = thing_4;
            let mut done_6 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&data, "decode", Args::new([encoding.clone()]))
                        .await?,
                ));
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:LookupError")?,
                        world.name("builtins:UnicodeDecodeError")?,
                    ]),
                )
                .await?
                {
                    done_6 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        world
            .call(
                &data,
                "decode",
                Args::new([text("utf-8")]).with("errors", text("replace")),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:_assert_windows`
fn assert_windows(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("gateway_windows is Windows-only")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_hermes_home`
fn hermes_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_cli.config:get_hermes_home").await?;
        call(
            world,
            "hermes_cli.gateway_windows:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:hermes_service_roots`
fn hermes_service_roots(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = call(
            world,
            "hermes_cli.gateway_windows:Path",
            Args::new([call(
                world,
                "hermes_cli.gateway_windows:project_root_str",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        Ok(Val::tuple([
            call(world, "builtins:str", Args::new([project_root.clone()])).await?,
            call(
                world,
                "builtins:str",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:Path",
                            Args::new([world.look_up("sys:executable").await?]),
                        )
                        .await?,
                        "parent",
                    )
                    .await?]),
            )
            .await?,
            call(
                world,
                "builtins:str",
                Args::new([op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_hermes_home",
                        Args::default(),
                    )
                    .await?,
                    &text("gateway-service"),
                )
                .await?]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.gateway_windows:_normalize_windows_path`
fn normalize_windows_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.call(&value, "strip", Args::default()).await?,
                                        "lstrip",
                                        Args::new([text("\"")]),
                                    )
                                    .await?,
                                "replace",
                                Args::new([text("\\"), text("/")]),
                            )
                            .await?,
                        "rstrip",
                        Args::new([text("/")]),
                    )
                    .await?,
                "casefold",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:hermes_owns_windows_service`
fn hermes_owns_windows_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let binpath = locals.take("binpath");
        let hermes_roots = locals.take("hermes_roots");
        let normalized_name = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world.call(&name, "casefold", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let char = thing_3;
                        if !(world
                            .is_true(&world.call(&char, "isalnum", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(char.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&normalized_name, "startswith", Args::new([text("hermes")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let candidate = call(
            world,
            "hermes_cli.gateway_windows:_normalize_windows_path",
            Args::new([binpath.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &hermes_roots).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let root = thing_7;
                if !world.is_true(&root).await? {
                    continue;
                }
                if (world
                    .is_true(
                        &world
                            .call(
                                &candidate,
                                "startswith",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &call(
                                        world,
                                        "hermes_cli.gateway_windows:_normalize_windows_path",
                                        Args::new([root.clone()]),
                                    )
                                    .await?,
                                    &text("/"),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        }))
    })
}

/// `hermes_cli.gateway_windows:_preserve_hermes_home_path`
fn preserve_hermes_home_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let candidate = call(
            world,
            "hermes_cli.gateway_windows:Path",
            Args::new([path.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            let home = call(
                world,
                "hermes_cli.gateway_windows:_hermes_home",
                Args::default(),
            )
            .await?;
            let resolved_home = world.call(&home, "resolve", Args::default()).await?;
            let resolved_candidate = world.call(&candidate, "resolve", Args::default()).await?;
            let home_key = call(
                world,
                "posixpath:normcase",
                Args::new([call(world, "builtins:str", Args::new([resolved_home.clone()])).await?]),
            )
            .await?;
            let candidate_key = call(
                world,
                "posixpath:normcase",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([resolved_candidate.clone()]),
                )
                .await?]),
            )
            .await?;
            if equal(
                world,
                &call(
                    world,
                    "posixpath:commonpath",
                    Args::new([list(vec![home_key.clone(), candidate_key.clone()])]),
                )
                .await?,
                &home_key,
            )
            .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:str",
                        Args::new([op(
                            world,
                            Op::Div,
                            &home,
                            &call(
                                world,
                                "posixpath:relpath",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([resolved_candidate.clone()]),
                                    )
                                    .await?,
                                    call(world, "builtins:str", Args::new([resolved_home.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?]),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:str", Args::new([candidate.clone()])).await
    })
}

/// `hermes_cli.gateway_windows:_quote_cmd_script_arg`
fn quote_cmd_script_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if (contains(world, &value, &text("\r")).await?)
            || (contains(world, &value, &text("\n")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("refusing to quote value containing newline: ");
                        shown_1 += &shown(world, &value, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&value).await? {
            return Ok(text("\"\""));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "re:search",
                    Args::new([text("[ \\t\"]"), value.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(value.clone());
        }
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("\""),
                &world
                    .call(&value, "replace", Args::new([text("\""), text("\"\"")]))
                    .await?,
            )
            .await?,
            &text("\""),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_quote_vbs_string`
fn quote_vbs_string(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if (contains(world, &value, &text("\r")).await?)
            || (contains(world, &value, &text("\n")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("refusing to quote VBScript value containing newline: ");
                        shown_1 += &shown(world, &value, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("\""),
                &world
                    .call(&value, "replace", Args::new([text("\""), text("\"\"")]))
                    .await?,
            )
            .await?,
            &text("\""),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_exec_schtasks`
fn exec_schtasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let schtasks = call(world, "shutil:which", Args::new([text("schtasks")])).await?;
        if schtasks.is_none() {
            return Ok(Val::tuple([
                Val::Int(1),
                text(""),
                text("schtasks.exe not found on PATH"),
            ]));
        }
        let mut done_1 = block(async {
            let proc = call(
                world,
                "subprocess:run",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    all_2.push(schtasks.clone());
                    all_2.extend(world.items(&args_).await?);
                    all_2
                })])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(false))
                .with("timeout", timeout.clone())
                .with(
                    "creationflags",
                    call(
                        world,
                        "hermes_cli.gateway_windows:windows_hide_flags",
                        Args::default(),
                    )
                    .await?,
                )
                .with("check", Val::Bool(false)),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                world.get(&proc, "returncode").await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_decode_schtasks_output",
                    Args::new([{
                        let first_3 = world.get(&proc, "stdout").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::from(Vec::new())
                        }
                    }]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_decode_schtasks_output",
                    Args::new([{
                        let first_4 = world.get(&proc, "stderr").await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::from(Vec::new())
                        }
                    }]),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Int(124), text(""), {
                        let mut shown_6 = String::new();
                        shown_6.push_str("schtasks timed out after ");
                        shown_6 += &shown(world, &timeout, ' ', "").await?;
                        shown_6.push_str("s");
                        Val::from(shown_6)
                    }])));
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_5.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Int(1), text(""), {
                        let mut shown_7 = String::new();
                        shown_7.push_str("schtasks invocation failed: ");
                        shown_7 += &shown(world, &e, ' ', "").await?;
                        Val::from(shown_7)
                    }])));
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

/// `hermes_cli.gateway_windows:_should_fall_back`
fn should_fall_back(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let detail = locals.take("detail");
        Ok({
            let first_2 = Val::Bool(equal(world, &code_, &Val::Int(124)).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_windows:_FALLBACK_PATTERNS")
                                .await?,
                            "search",
                            Args::new([{
                                let first_1 = detail.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_windows:_is_access_denied`
fn is_access_denied(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let detail = locals.take("detail");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_windows:_ACCESS_DENIED_PATTERN")
                        .await?,
                    "search",
                    Args::new([{
                        let first_1 = detail.clone();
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

/// `hermes_cli.gateway_windows:_is_running_as_admin`
fn is_running_as_admin(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let process_is_elevated = world.look_up("hermes_dir_acl:process_is_elevated").await?;
        world
            .call(&process_is_elevated, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.gateway_windows:_current_profile_cli_args`
fn current_profile_cli_args(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_arg = world.look_up("hermes_cli.gateway:_profile_arg").await?;
        let profile_arg_2 = world
            .call(&profile_arg, "__call__", Args::default())
            .await?;
        Ok(if world.is_true(&profile_arg_2).await? {
            call(world, "shlex:split", Args::new([profile_arg_2.clone()])).await?
        } else {
            list(vec![])
        })
    })
}

/// `hermes_cli.gateway_windows:_launch_elevated_gateway_command`
fn launch_elevated_gateway_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let extra_args = locals.take("extra_args");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let args_ = list({
            let mut all_1 = Vec::new();
            all_1.push(text("-m"));
            all_1.push(text("hermes_cli.main"));
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_current_profile_cli_args",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(text("gateway"));
            all_1.push(command.clone());
            all_1.extend(
                world
                    .items(&{
                        let first_2 = extra_args.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    })
                    .await?,
            );
            all_1
        });
        let params = call(world, "subprocess:list2cmdline", Args::new([args_.clone()])).await?;
        let cwd = call(
            world,
            "hermes_cli.gateway_windows:project_root_str",
            Args::default(),
        )
        .await?;
        let mut result = Val::None;
        let mut done_3 = block(async {
            result = world
                .call(
                    &world
                        .get(&world.look_up("ctypes").await?, "windll.shell32")
                        .await?,
                    "ShellExecuteW",
                    Args::new([
                        Val::None,
                        text("runas"),
                        world.look_up("sys:executable").await?,
                        params.clone(),
                        cwd.clone(),
                        Val::Int(0),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("⚠ Could not launch elevated gateway ");
                            shown_5 += &shown(world, &command, ' ', "").await?;
                            shown_5.push_str(" prompt: ");
                            shown_5 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &result, &Val::Int(32), std::cmp::Ordering::is_le).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("⚠ Elevated gateway ");
                    shown_6 += &shown(world, &command, ' ', "").await?;
                    shown_6.push_str(" prompt was not started (ShellExecuteW=");
                    shown_6 += &shown(world, &result, ' ', "").await?;
                    shown_6.push_str(")");
                    Val::from(shown_6)
                }]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_windows:_launch_elevated_install`
fn launch_elevated_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let start_now = locals.take("start_now");
        let start_on_login = locals.take("start_on_login");
        let overrides = {
            let new_1 = NewDict::default();
            new_1.put(text("HERMES_GATEWAY_ELEVATED_HANDOFF"), text("1"));
            new_1.done()
        };
        let extra_args = list(vec![text("--elevated-handoff")]);
        if world.is_true(&force).await? {
            world
                .call(&extra_args, "append", Args::new([text("--force")]))
                .await?;
        }
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    start_now.clone(),
                    text("HERMES_GATEWAY_INSTALL_START_NOW"),
                    text("start-now"),
                ]),
                Val::tuple([
                    start_on_login.clone(),
                    text("HERMES_GATEWAY_INSTALL_START_ON_LOGIN"),
                    text("start-on-login"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let choice = part_4;
            let env_key = part_5;
            let flag = part_6;
            if !choice.is_none() {
                put_item(
                    world,
                    &overrides,
                    &env_key,
                    if world.is_true(&choice).await? {
                        text("1")
                    } else {
                        text("0")
                    },
                )
                .await?;
                world
                    .call(
                        &extra_args,
                        "append",
                        Args::new([if world.is_true(&choice).await? {
                            {
                                let mut shown_7 = String::new();
                                shown_7.push_str("--");
                                shown_7 += &shown(world, &flag, ' ', "").await?;
                                Val::from(shown_7)
                            }
                        } else {
                            {
                                let mut shown_8 = String::new();
                                shown_8.push_str("--no-");
                                shown_8 += &shown(world, &flag, ' ', "").await?;
                                Val::from(shown_8)
                            }
                        }]),
                    )
                    .await?;
            }
        }
        let saved = {
            let new_9 = NewDict::default();
            let mut each_10 = Each::of(world, &overrides).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let key_2 = thing_11;
                new_9.put(
                    key_2.clone(),
                    call(world, "os:environ.get", Args::new([key_2.clone()])).await?,
                );
            }
            new_9.done()
        };
        let done_12 = block(async {
            call(world, "os:environ.update", Args::new([overrides.clone()])).await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_windows:_launch_elevated_gateway_command",
                    Args::new([text("install"), extra_args.clone()]),
                )
                .await?,
            ));
        })
        .await;
        let end_13 = block(async {
            let mut each_14 =
                Each::of(world, &world.call(&saved, "items", Args::default()).await?).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_15).await?;
                let key = part_16;
                let old = part_17;
                if old.is_none() {
                    call(world, "os:environ.pop", Args::new([key.clone(), Val::None])).await?;
                } else {
                    let new_18 = old.clone();
                    put_item(world, &world.look_up("os:environ").await?, &key, new_18).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_13 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:get_task_name`
fn get_task_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let profile_suffix = world.look_up("hermes_cli.gateway:_profile_suffix").await?;
        let suffix = world
            .call(&profile_suffix, "__call__", Args::default())
            .await?;
        Ok(if world.is_true(&suffix).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_windows:_TASK_NAME_DEFAULT")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("_");
                shown_1 += &shown(world, &suffix, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            world
                .look_up("hermes_cli.gateway_windows:_TASK_NAME_DEFAULT")
                .await?
        })
    })
}

/// `hermes_cli.gateway_windows:_sanitize_filename`
fn sanitize_filename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "re:sub",
            Args::new([text("[<>:\"/\\\\|?*\\x00-\\x1f]"), text("_"), value.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:get_task_script_path`
fn get_task_script_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let script_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway_windows:_hermes_home",
                Args::default(),
            )
            .await?,
            &text("gateway-service"),
        )
        .await?;
        world
            .call(
                &script_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        op(world, Op::Div, &script_dir, &{
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_sanitize_filename",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_windows:get_task_name",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".cmd");
            Val::from(shown_1)
        })
        .await
    })
}

/// `hermes_cli.gateway_windows:_startup_dir`
fn startup_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let appdata = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("APPDATA"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&appdata).await? {
            return op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "hermes_cli.gateway_windows:Path",
                                    Args::new([appdata.clone()]),
                                )
                                .await?,
                                &text("Microsoft"),
                            )
                            .await?,
                            &text("Windows"),
                        )
                        .await?,
                        &text("Start Menu"),
                    )
                    .await?,
                    &text("Programs"),
                )
                .await?,
                &text("Startup"),
            )
            .await;
        }
        let userprofile = {
            let first_1 = world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("USERPROFILE"), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &call(world, "os:environ.get", Args::new([text("HOME"), text("")])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            }
        };
        if !world.is_true(&userprofile).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "neither APPDATA nor USERPROFILE is set — cannot resolve Startup folder",
                    )]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway_windows:Path",
                    Args::new([userprofile.clone()]),
                )
                .await?,
                "joinpath",
                Args::new([
                    text("AppData"),
                    text("Roaming"),
                    text("Microsoft"),
                    text("Windows"),
                    text("Start Menu"),
                    text("Programs"),
                    text("Startup"),
                ]),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:get_startup_entry_path`
fn get_startup_entry_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway_windows:_startup_dir",
                Args::default(),
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_sanitize_filename",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway_windows:get_task_name",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".vbs");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_legacy_startup_entry_path`
fn legacy_startup_entry_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway_windows:_startup_dir",
                Args::default(),
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_sanitize_filename",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway_windows:get_task_name",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".cmd");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_startup_staging_path`
fn startup_staging_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway_windows:get_startup_entry_path",
                    Args::default(),
                )
                .await?,
                "with_suffix",
                Args::new([text(".tmp")]),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:_stable_gateway_working_dir`
fn stable_gateway_working_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let mut home = locals.take("home");
        let get_hermes_home = world.look_up("hermes_cli.config:get_hermes_home").await?;
        let mut done_1 = block(async {
            home = if !home.is_none() {
                home.clone()
            } else {
                world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?
            };
            if world.is_true(&home).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway_windows:Path",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway_windows:Path",
                            Args::new([home.clone()]),
                        )
                        .await?]),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:str", Args::new([project_root.clone()])).await
    })
}

/// `hermes_cli.gateway_windows:_gateway_run_argv`
fn gateway_run_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let python_exe = locals.take("python_exe");
        let profile_arg = locals.take("profile_arg");
        let program = locals.take("program");
        let argv = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = program.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([python_exe.clone(), text("-m"), text("hermes_cli.main")])
                }
            }]),
        )
        .await?;
        if world.is_true(&profile_arg).await? {
            world
                .call(
                    &argv,
                    "extend",
                    Args::new([world.call(&profile_arg, "split", Args::default()).await?]),
                )
                .await?;
        }
        world
            .call(
                &argv,
                "extend",
                Args::new([list(vec![text("gateway"), text("run")])]),
            )
            .await?;
        Ok(argv.clone())
    })
}

/// `hermes_cli.gateway_windows:_launcher_settings`
fn launcher_settings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let project_root = world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?;
        let profile_arg = world.look_up("hermes_cli.gateway:_profile_arg").await?;
        let get_python_path = world.look_up("hermes_cli.gateway:get_python_path").await?;
        let hermes_home = call(
            world,
            "builtins:str",
            Args::new([if !home.is_none() {
                home.clone()
            } else {
                call(
                    world,
                    "hermes_cli.gateway_windows:_hermes_home",
                    Args::default(),
                )
                .await?
            }]),
        )
        .await?;
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                Args::new([world
                    .call(&get_python_path, "__call__", Args::default())
                    .await?]),
            )
            .await?,
            call(
                world,
                "hermes_cli.gateway_windows:_stable_gateway_working_dir",
                Args::new([project_root.clone(), home.clone()]),
            )
            .await?,
            hermes_home.clone(),
            world
                .call(&profile_arg, "__call__", Args::new([hermes_home.clone()]))
                .await?,
        ]))
    })
}

/// `hermes_cli.gateway_windows:_launcher_pythonpath_entries`
fn launcher_pythonpath_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra_pythonpath = locals.take("extra_pythonpath");
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push(
                call(
                    world,
                    "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_windows:Path",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway_windows:project_root_str",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?,
            );
            all_1.extend(
                world
                    .items(&list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &extra_pythonpath).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let entry = thing_4;
                            all_2.push(
                                call(
                                    world,
                                    "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                                    Args::new([entry.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_2
                    }))
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.gateway_windows:_build_gateway_cmd_script`
fn build_gateway_cmd_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let python_path = locals.take("python_path");
        let working_dir = locals.take("working_dir");
        let hermes_home = locals.take("hermes_home");
        let profile_arg = locals.take("profile_arg");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_resolve_detached_python",
                Args::new([python_path.clone()]),
            )
            .await?,
        )
        .await?;
        let python_exe_path = part_1;
        let venv_dir = part_2;
        let extra_pythonpath = part_3;
        let pythonpath = world
            .call(
                &text(";"),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    all_4.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "hermes_cli.gateway_windows:_launcher_pythonpath_entries",
                                    Args::new([extra_pythonpath.clone()]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_4.push(text("%PYTHONPATH%"));
                    all_4
                })]),
            )
            .await?;
        let program = call(
            world,
            "hermes_cli.gateway_windows:logon_program",
            Args::new([python_exe_path.clone()]),
        )
        .await?;
        let lines = list({
            let mut all_5 = Vec::new();
            all_5.push(text("@echo off"));
            all_5.push({
                let mut shown_6 = String::new();
                shown_6.push_str("rem ");
                shown_6 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_windows:_TASK_DESCRIPTION")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            });
            all_5.push({
                let mut shown_7 = String::new();
                shown_7.push_str("cd /d ");
                shown_7 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_quote_cmd_script_arg",
                        Args::new([working_dir.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            });
            all_5.push({
                let mut shown_8 = String::new();
                shown_8.push_str("set \"HERMES_HOME=");
                shown_8 += &shown(world, &hermes_home, ' ', "").await?;
                shown_8.push_str("\"");
                Val::from(shown_8)
            });
            all_5.extend(
                world
                    .items(&list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_windows:_GATEWAY_ENV")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let [part_12, part_13] = unpack(world, &thing_11).await?;
                            let k = part_12;
                            let v = part_13;
                            all_9.push({
                                let mut shown_14 = String::new();
                                shown_14.push_str("set \"");
                                shown_14 += &shown(world, &k, ' ', "").await?;
                                shown_14.push_str("=");
                                shown_14 += &shown(world, &v, ' ', "").await?;
                                shown_14.push_str("\"");
                                Val::from(shown_14)
                            });
                        }
                        all_9
                    }))
                    .await?,
            );
            all_5.push({
                let mut shown_15 = String::new();
                shown_15.push_str("set \"VIRTUAL_ENV=");
                shown_15 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                        Args::new([venv_dir.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_15.push_str("\"");
                Val::from(shown_15)
            });
            all_5.push({
                let mut shown_16 = String::new();
                shown_16.push_str("set \"PYTHONPATH=");
                shown_16 += &shown(world, &pythonpath, ' ', "").await?;
                shown_16.push_str("\"");
                Val::from(shown_16)
            });
            all_5.extend(
                world
                    .items(&world.call(&program, "cmd_guard", Args::default()).await?)
                    .await?,
            );
            all_5.push(
                world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([list({
                            let mut all_17 = Vec::new();
                            let mut each_18 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.gateway_windows:_gateway_run_argv",
                                    Args::new([
                                        python_exe_path.clone(),
                                        profile_arg.clone(),
                                        world.get(&program, "argv").await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_19) = each_18.next(world).await? {
                                let a = thing_19;
                                all_17.push(
                                    call(
                                        world,
                                        "hermes_cli.gateway_windows:_quote_cmd_script_arg",
                                        Args::new([a.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_17
                        })]),
                    )
                    .await?,
            );
            all_5.push(text("exit /b 0"));
            all_5
        });
        op(
            world,
            Op::Add,
            &world
                .call(&text("\r\n"), "join", Args::new([lines.clone()]))
                .await?,
            &text("\r\n"),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_build_gateway_vbs_script`
fn build_gateway_vbs_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let python_path = locals.take("python_path");
        let working_dir = locals.take("working_dir");
        let hermes_home = locals.take("hermes_home");
        let profile_arg = locals.take("profile_arg");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_resolve_detached_python",
                Args::new([python_path.clone()]),
            )
            .await?,
        )
        .await?;
        let python_exe_path = part_1;
        let venv_dir = part_2;
        let extra_pythonpath = part_3;
        let program = call(
            world,
            "hermes_cli.gateway_windows:logon_program",
            Args::new([python_exe_path.clone()]),
        )
        .await?;
        let command_line = call(
            world,
            "subprocess:list2cmdline",
            Args::new([call(
                world,
                "hermes_cli.gateway_windows:_gateway_run_argv",
                Args::new([
                    python_exe_path.clone(),
                    profile_arg.clone(),
                    world.get(&program, "argv").await?,
                ]),
            )
            .await?]),
        )
        .await?;
        let static_pythonpath = call(
            world,
            "os:pathsep.join",
            Args::new([call(
                world,
                "hermes_cli.gateway_windows:_launcher_pythonpath_entries",
                Args::new([extra_pythonpath.clone()]),
            )
            .await?]),
        )
        .await?;
        let q = world
            .look_up("hermes_cli.gateway_windows:_quote_vbs_string")
            .await?;
        let lines = list({
            let mut all_4 = Vec::new();
            all_4.push({
                let mut shown_5 = String::new();
                shown_5.push_str("' ");
                shown_5 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_windows:_TASK_DESCRIPTION")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            });
            all_4.push(text("Option Explicit"));
            all_4.push(text("Dim sh, env, existing_pp, code"));
            all_4.push(text("Set sh = CreateObject(\"WScript.Shell\")"));
            all_4.push(text("Set env = sh.Environment(\"PROCESS\")"));
            all_4.push({
                let mut shown_6 = String::new();
                shown_6.push_str("env.Item(");
                shown_6 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([text("HERMES_HOME")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(") = ");
                shown_6 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([hermes_home.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            });
            all_4.extend(
                world
                    .items(&list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_windows:_GATEWAY_ENV")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let [part_10, part_11] = unpack(world, &thing_9).await?;
                            let k = part_10;
                            let v = part_11;
                            all_7.push({
                                let mut shown_12 = String::new();
                                shown_12.push_str("env.Item(");
                                shown_12 += &shown(
                                    world,
                                    &world.call(&q, "__call__", Args::new([k.clone()])).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_12.push_str(") = ");
                                shown_12 += &shown(
                                    world,
                                    &world.call(&q, "__call__", Args::new([v.clone()])).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            });
                        }
                        all_7
                    }))
                    .await?,
            );
            all_4.push({
                let mut shown_13 = String::new();
                shown_13.push_str("env.Item(");
                shown_13 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([text("VIRTUAL_ENV")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_13.push_str(") = ");
                shown_13 += &shown(
                    world,
                    &world
                        .call(
                            &q,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                                Args::new([venv_dir.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_13)
            });
            all_4.push({
                let mut shown_14 = String::new();
                shown_14.push_str("existing_pp = env.Item(");
                shown_14 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([text("PYTHONPATH")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_14.push_str(")");
                Val::from(shown_14)
            });
            all_4.push(text("If Len(existing_pp) > 0 Then"));
            all_4.push({
                let mut shown_15 = String::new();
                shown_15.push_str("  env.Item(");
                shown_15 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([text("PYTHONPATH")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_15.push_str(") = ");
                shown_15 += &shown(
                    world,
                    &world
                        .call(
                            &q,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Add,
                                &static_pythonpath,
                                &world.look_up("os:pathsep").await?,
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_15.push_str(" & existing_pp");
                Val::from(shown_15)
            });
            all_4.push(text("Else"));
            all_4.push({
                let mut shown_16 = String::new();
                shown_16.push_str("  env.Item(");
                shown_16 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([text("PYTHONPATH")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_16.push_str(") = ");
                shown_16 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([static_pythonpath.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_16)
            });
            all_4.push(text("End If"));
            all_4.push({
                let mut shown_17 = String::new();
                shown_17.push_str("sh.CurrentDirectory = ");
                shown_17 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([working_dir.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_17)
            });
            all_4.extend(
                world
                    .items(&world.call(&program, "vbs_guard", Args::default()).await?)
                    .await?,
            );
            all_4.push({
                let mut shown_18 = String::new();
                shown_18.push_str("code = sh.Run(");
                shown_18 += &shown(
                    world,
                    &world
                        .call(&q, "__call__", Args::new([command_line.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_18.push_str(", 0, True)");
                Val::from(shown_18)
            });
            all_4.push(
                world
                    .look_up("hermes_cli.gateway_windows:_LAUNCHER_FATAL_CONFIG_EXIT")
                    .await?,
            );
            all_4.push(
                call(
                    world,
                    "hermes_cli.gateway_windows:_launcher_owned_exit_line",
                    Args::new([hermes_home.clone()]),
                )
                .await?,
            );
            all_4.push(text("WScript.Quit code"));
            all_4
        });
        op(
            world,
            Op::Add,
            &world
                .call(&text("\r\n"), "join", Args::new([lines.clone()]))
                .await?,
            &text("\r\n"),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_build_startup_launcher`
fn build_startup_launcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let build_startup_launcher = world
            .look_up("hermes_cli.gateway_windows_startup:build_startup_launcher")
            .await?;
        world
            .call(
                &build_startup_launcher,
                "__call__",
                Args::new([
                    script_path.clone(),
                    world
                        .look_up("hermes_cli.gateway_windows:_TASK_DESCRIPTION")
                        .await?,
                    world
                        .look_up("hermes_cli.gateway_windows:_quote_vbs_string")
                        .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:_launcher_scripts`
fn launcher_scripts(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_render_launchers",
            Args::new([
                call(
                    world,
                    "hermes_cli.gateway_windows:_launcher_settings",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:get_task_script_path",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_render_launchers`
fn render_launchers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let settings = locals.take("settings");
        let script_path = locals.take("script_path");
        let build_decision_launcher = world
            .look_up("hermes_cli.gateway_windows_startup:build_decision_launcher")
            .await?;
        let decision_launcher_path = world
            .look_up("hermes_cli.gateway_windows_startup:decision_launcher_path")
            .await?;
        Ok(list(vec![
            Val::tuple([
                script_path.clone(),
                call(
                    world,
                    "hermes_cli.gateway_windows:_build_gateway_cmd_script",
                    Args::default().all(&settings, world).await?,
                )
                .await?,
                text("utf-8"),
            ]),
            Val::tuple([
                world
                    .call(&script_path, "with_suffix", Args::new([text(".vbs")]))
                    .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_build_gateway_vbs_script",
                    Args::default().all(&settings, world).await?,
                )
                .await?,
                text("utf-16"),
            ]),
            Val::tuple([
                world
                    .call(
                        &decision_launcher_path,
                        "__call__",
                        Args::new([script_path.clone()]),
                    )
                    .await?,
                world
                    .call(
                        &build_decision_launcher,
                        "__call__",
                        Args::new([
                            settings.clone(),
                            world
                                .look_up("hermes_cli.gateway_windows:_quote_vbs_string")
                                .await?,
                        ]),
                    )
                    .await?,
                text("utf-16"),
            ]),
        ]))
    })
}

/// `hermes_cli.gateway_windows:_write_launcher_scripts`
fn write_launcher_scripts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scripts = locals.take("scripts");
        let mut each_1 = Each::of(world, &scripts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let path = part_3;
            let content = part_4;
            let encoding = part_5;
            let tmp = if equal(world, &encoding, &text("utf-8")).await? {
                world
                    .call(&path, "with_suffix", Args::new([text(".tmp")]))
                    .await?
            } else {
                world
                    .call(
                        &path,
                        "with_name",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world.get(&path, "name").await?,
                            &text(".tmp"),
                        )
                        .await?]),
                    )
                    .await?
            };
            call(
                world,
                "hermes_cli.gateway_windows:_atomic_write",
                Args::new([path.clone(), content.clone(), tmp.clone()])
                    .with("encoding", encoding.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_write_task_script`
fn write_task_script(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let scripts = call(
            world,
            "hermes_cli.gateway_windows:_launcher_scripts",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_write_launcher_scripts",
            Args::new([scripts.clone()]),
        )
        .await?;
        item(
            world,
            &item(world, &scripts, &Val::Int(0)).await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:launcher_script_drift`
fn launcher_script_drift(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let drift = list(vec![]);
        let mut scripts = Val::None;
        let mut done_1 = block(async {
            scripts = call(
                world,
                "hermes_cli.gateway_windows:_launcher_scripts",
                Args::default(),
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
                &world
                    .look_up("hermes_cli.gateway_windows:AliasUnavailable")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(drift.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut current = Val::None;
        let mut each_3 = Each::of(world, &scripts).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
            let path = part_5;
            let content = part_6;
            let encoding = part_7;
            let mut done_8 = block(async {
                current = Val::Bool(
                    equal(
                        world,
                        &world.call(&path, "read_bytes", Args::default()).await?,
                        &world
                            .call(&content, "encode", Args::new([encoding.clone()]))
                            .await?,
                    )
                    .await?,
                );
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    done_8 = block(async {
                        current = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !world.is_true(&current).await? {
                world
                    .call(
                        &drift,
                        "append",
                        Args::new([world.get(&path, "name").await?]),
                    )
                    .await?;
            }
        }
        Ok(drift.clone())
    })
}

/// `hermes_cli.gateway_windows:_atomic_write`
fn atomic_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let content = locals.take("content");
        let tmp = locals.take("tmp");
        let encoding = locals.take("encoding");
        let done_1 = block(async {
            world
                .call(
                    &tmp,
                    "write_text",
                    Args::new([content.clone()])
                        .with("encoding", encoding.clone())
                        .with("newline", text("")),
                )
                .await?;
            world
                .call(&tmp, "replace", Args::new([path.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let mut done_3 = block(async {
                world
                    .call(
                        &tmp,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_resolve_task_user`
fn resolve_task_user(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let username = {
            let first_2 = call(world, "os:environ.get", Args::new([text("USERNAME")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(world, "os:environ.get", Args::new([text("USER")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(world, "os:environ.get", Args::new([text("LOGNAME")])).await?
                    }
                }
            }
        };
        if !world.is_true(&username).await? {
            return Ok(Val::None);
        }
        if contains(world, &username, &text("\\")).await? {
            return Ok(username.clone());
        }
        let domain = call(world, "os:environ.get", Args::new([text("USERDOMAIN")])).await?;
        Ok(if world.is_true(&domain).await? {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &domain, ' ', "").await?;
                shown_3.push_str("\\");
                shown_3 += &shown(world, &username, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            username.clone()
        })
    })
}

/// `hermes_cli.gateway_windows:_build_scheduled_task_xml`
fn build_scheduled_task_xml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let launcher_path = locals.take("launcher_path");
        let user = locals.take("user");
        let user_principal = if world.is_true(&user).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("\n      <UserId>");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:escape",
                        Args::new([user.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("</UserId>");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Task version=\"1.4\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n  <RegistrationInfo>\n    <Description>");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:escape",
                    Args::new([world
                        .look_up("hermes_cli.gateway_windows:_TASK_DESCRIPTION")
                        .await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("</Description>\n  </RegistrationInfo>\n  <Triggers>\n    <LogonTrigger>\n      <Enabled>true</Enabled>\n      <Delay>");
            shown_2 += &shown(
                world,
                &world
                    .look_up("hermes_cli.gateway_windows:_TASK_LOGON_DELAY")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("</Delay>\n    </LogonTrigger>\n  </Triggers>\n  <Principals>\n    <Principal id=\"Author\">");
            shown_2 += &shown(world, &user_principal, ' ', "").await?;
            shown_2.push_str("\n      <LogonType>InteractiveToken</LogonType>\n      <RunLevel>LeastPrivilege</RunLevel>\n    </Principal>\n  </Principals>\n  <Settings>\n    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n    <AllowHardTerminate>true</AllowHardTerminate>\n    <StartWhenAvailable>true</StartWhenAvailable>\n    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\n    <IdleSettings>\n      <StopOnIdleEnd>false</StopOnIdleEnd>\n      <RestartOnIdle>false</RestartOnIdle>\n    </IdleSettings>\n    <AllowStartOnDemand>true</AllowStartOnDemand>\n    <Enabled>true</Enabled>\n    <Hidden>false</Hidden>\n    <RunOnlyIfIdle>false</RunOnlyIfIdle>\n    <WakeToRun>false</WakeToRun>\n    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n    <Priority>7</Priority>\n    <RestartOnFailure>\n      <Interval>");
            shown_2 += &shown(
                world,
                &world
                    .look_up("hermes_cli.gateway_windows:_TASK_RESTART_INTERVAL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("</Interval>\n      <Count>");
            shown_2 += &shown(
                world,
                &world
                    .look_up("hermes_cli.gateway_windows:_TASK_RESTART_COUNT")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("</Count>\n    </RestartOnFailure>\n  </Settings>\n  <Actions Context=\"Author\">\n    <Exec>\n      <Command>wscript.exe</Command>\n      <Arguments>//B //Nologo \"");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:escape",
                    Args::new([
                        call(world, "builtins:str", Args::new([launcher_path.clone()])).await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("\"</Arguments>\n    </Exec>\n  </Actions>\n</Task>\n");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.gateway_windows:_install_scheduled_task`
fn install_scheduled_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        let script_path = locals.take("script_path");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_exec_schtasks",
                Args::new([list(vec![
                    text("/Delete"),
                    text("/F"),
                    text("/TN"),
                    task_name.clone(),
                ])]),
            )
            .await?,
        )
        .await?;
        let delete_code = part_1;
        let delete_out = part_2;
        let delete_err = part_3;
        let mut delete_detail = world
            .call(
                &{
                    let first_5 = delete_err.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        {
                            let first_4 = delete_out.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world.call(&delete_detail, "lower", Args::default()).await?,
            &text("cannot find"),
        )
        .await?
        {
            delete_detail = text("");
        }
        if (!equal(world, &delete_code, &Val::Int(0)).await?)
            && world.is_true(&delete_detail).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_is_access_denied",
                        Args::new([delete_detail.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::tuple([Val::Bool(false), {
                let mut shown_6 = String::new();
                shown_6.push_str("schtasks /Delete failed (code ");
                shown_6 += &shown(world, &delete_code, ' ', "").await?;
                shown_6.push_str("): ");
                shown_6 += &shown(world, &delete_detail, ' ', "").await?;
                Val::from(shown_6)
            }]));
        }
        let user = call(
            world,
            "hermes_cli.gateway_windows:_resolve_task_user",
            Args::default(),
        )
        .await?;
        let launcher_path = world
            .call(&script_path, "with_suffix", Args::new([text(".vbs")]))
            .await?;
        let xml_path = world
            .call(
                &launcher_path,
                "with_suffix",
                Args::new([text(".task.xml")]),
            )
            .await?;
        world
            .call(
                &xml_path,
                "write_text",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:_build_scheduled_task_xml",
                    Args::new([task_name.clone(), launcher_path.clone(), user.clone()]),
                )
                .await?])
                .with("encoding", text("utf-16"))
                .with("newline", text("")),
            )
            .await?;
        let mut last_code = Val::None;
        let mut last_err = Val::None;
        let done_7 = block(async {
            let [part_8, part_9, part_10] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_exec_schtasks",
                    Args::new([list(vec![
                        text("/Create"),
                        text("/F"),
                        text("/TN"),
                        task_name.clone(),
                        text("/XML"),
                        call(world, "builtins:str", Args::new([xml_path.clone()])).await?,
                    ])]),
                )
                .await?,
            )
            .await?;
            let code_ = part_8;
            let out = part_9;
            let err = part_10;
            if equal(world, &code_, &Val::Int(0)).await? {
                return Ok(Flow::Return(Val::tuple([Val::Bool(true), {
                    let mut shown_11 = String::new();
                    shown_11.push_str("Created Scheduled Task ");
                    shown_11 += &shown(world, &task_name, 'r', "").await?;
                    Val::from(shown_11)
                }])));
            }
            let [part_14, part_15] = unpack(
                world,
                &Val::tuple([code_.clone(), {
                    let first_13 = err.clone();
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        {
                            let first_12 = out.clone();
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("")
                            }
                        }
                    }
                }]),
            )
            .await?;
            last_code = part_14;
            last_err = part_15;
            Ok(Flow::Next)
        })
        .await;
        let end_16 = block(async {
            let mut done_17 = block(async {
                world
                    .call(
                        &xml_path,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_17 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.name("builtins:OSError")?).await? {
                    done_17 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_17? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_16 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&delete_detail).await? {
            last_err = {
                let mut shown_19 = String::new();
                shown_19 += &shown(
                    world,
                    &world.call(&last_err, "strip", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_19.push_str(" (delete detail: ");
                shown_19 += &shown(world, &delete_detail, ' ', "").await?;
                shown_19.push_str(")");
                Val::from(shown_19)
            };
        }
        Ok(Val::tuple([Val::Bool(false), {
            let mut shown_20 = String::new();
            shown_20.push_str("schtasks /Create failed (code ");
            shown_20 += &shown(world, &last_code, ' ', "").await?;
            shown_20.push_str("): ");
            shown_20 += &shown(
                world,
                &world.call(&last_err, "strip", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_20)
        }]))
    })
}

/// `hermes_cli.gateway_windows:_install_startup_entry`
fn install_startup_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let entry = call(
            world,
            "hermes_cli.gateway_windows:get_startup_entry_path",
            Args::default(),
        )
        .await?;
        world
            .call(
                &world.get(&entry, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_atomic_write",
            Args::new([
                entry.clone(),
                call(
                    world,
                    "hermes_cli.gateway_windows:_build_startup_launcher",
                    Args::new([script_path.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_startup_staging_path",
                    Args::default(),
                )
                .await?,
            ])
            .with("encoding", text("utf-16")),
        )
        .await?;
        let legacy_entry = call(
            world,
            "hermes_cli.gateway_windows:_legacy_startup_entry_path",
            Args::default(),
        )
        .await?;
        let mut done_1 = block(async {
            if world
                .is_true(&world.call(&legacy_entry, "exists", Args::default()).await?)
                .await?
            {
                world.call(&legacy_entry, "unlink", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(entry.clone())
    })
}

/// `hermes_cli.gateway_windows:_remove_startup_entries`
fn remove_startup_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = list(vec![]);
        let warnings = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.gateway_windows:get_startup_entry_path",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_legacy_startup_entry_path",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                world.call(&path, "unlink", Args::default()).await?;
                world
                    .call(
                        &done,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("Removed redundant Windows login item: ");
                            shown_4 += &shown(world, &path, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &warnings,
                                "append",
                                Args::new([{
                                    let mut shown_6 = String::new();
                                    shown_6.push_str(
                                        "Could not remove redundant Windows login item: ",
                                    );
                                    shown_6 += &shown(world, &path, ' ', "").await?;
                                    shown_6.push_str(
                                        " (locked or access denied; it still fires at logon)",
                                    );
                                    Val::from(shown_6)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::tuple([done.clone(), warnings.clone()]))
    })
}

/// `hermes_cli.gateway_windows:redundant_autostart_entries`
fn redundant_autostart_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    call(
                        world,
                        "hermes_cli.gateway_windows:get_startup_entry_path",
                        Args::default(),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.gateway_windows:_legacy_startup_entry_path",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(&world.call(&p, "exists", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(entries.clone());
        }
        item(
            world,
            &entries,
            &slice(world, Val::Int(1), Val::None, Val::None).await?,
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:reconcile_autostart_launchers`
fn reconcile_autostart_launchers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.gateway_windows:_remove_startup_entries",
                Args::default(),
            )
            .await;
        }
        let legacy = call(
            world,
            "hermes_cli.gateway_windows:_legacy_startup_entry_path",
            Args::default(),
        )
        .await?;
        if world
            .is_true(&world.call(&legacy, "exists", Args::default()).await?)
            .await?
        {
            let mut entry = Val::None;
            let mut done_1 = block(async {
                entry = call(
                    world,
                    "hermes_cli.gateway_windows:_install_startup_entry",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_windows:task_launcher_script",
                        Args::default(),
                    )
                    .await?]),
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
                    &world
                        .look_up("hermes_cli.gateway_windows:AliasUnavailable")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            list(vec![]),
                            list(vec![
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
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
            if world
                .is_true(&world.call(&legacy, "exists", Args::default()).await?)
                .await?
            {
                return Ok(Val::tuple([
                    list(vec![]),
                    list(vec![{
                        let mut shown_3 = String::new();
                        shown_3.push_str("Could not remove legacy Windows login item: ");
                        shown_3 += &shown(world, &legacy, ' ', "").await?;
                        shown_3
                            .push_str(" (locked or access denied; it still fires at logon beside ");
                        shown_3 += &shown(world, &entry, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    }]),
                ]));
            }
            return Ok(Val::tuple([
                list(vec![{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Migrated legacy Windows login item to: ");
                    shown_4 += &shown(world, &entry, ' ', "").await?;
                    Val::from(shown_4)
                }]),
                list(vec![]),
            ]));
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:get_startup_entry_path",
                            Args::default(),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway_windows:_install_startup_entry",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:get_task_script_path",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::tuple([list(vec![]), list(vec![])]))
    })
}

/// `hermes_cli.gateway_windows:_resolve_detached_python`
fn resolve_detached_python(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut python_exe = locals.take("python_exe");
        let mut p = call(
            world,
            "hermes_cli.gateway_windows:Path",
            Args::new([python_exe.clone()]),
        )
        .await?;
        if contains(
            world,
            &Val::tuple([text("pythonw.exe"), text("pythonw")]),
            &world
                .call(&world.get(&p, "name").await?, "lower", Args::default())
                .await?,
        )
        .await?
        {
            let sibling = world
                .call(
                    &p,
                    "with_name",
                    Args::new([if world.is_true(&world.get(&p, "suffix").await?).await? {
                        text("python.exe")
                    } else {
                        text("python")
                    }]),
                )
                .await?;
            let mut done_1 = block(async {
                if world
                    .is_true(&world.call(&sibling, "exists", Args::default()).await?)
                    .await?
                {
                    p = sibling.clone();
                    python_exe = call(world, "builtins:str", Args::new([sibling.clone()])).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::tuple([
            python_exe.clone(),
            world.get(&p, "parent.parent").await?,
            list(vec![]),
        ]))
    })
}

/// `hermes_cli.gateway_windows:_prepend_pythonpath`
fn prepend_pythonpath(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_overlay = locals.take("env_overlay");
        let entries = locals.take("entries");
        let clean_entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !world.is_true(&entry).await? {
                    continue;
                }
                all_1.push(entry.clone());
            }
            all_1
        });
        if !world.is_true(&clean_entries).await? {
            return Ok(Val::None);
        }
        let existing = call(
            world,
            "os:environ.get",
            Args::new([text("PYTHONPATH"), text("")]),
        )
        .await?;
        if world.is_true(&existing).await? {
            world
                .call(&clean_entries, "append", Args::new([existing.clone()]))
                .await?;
        }
        put_item(
            world,
            &env_overlay,
            &text("PYTHONPATH"),
            call(world, "os:pathsep.join", Args::new([clean_entries.clone()])).await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_build_gateway_argv`
fn build_gateway_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let project_root = world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_launcher_settings",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let python_path = part_1;
        let working_dir = part_2;
        let hermes_home = part_3;
        let profile_arg = part_4;
        let [part_5, part_6, part_7] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_resolve_detached_python",
                Args::new([python_path.clone()]),
            )
            .await?,
        )
        .await?;
        let python_exe = part_5;
        let venv_dir = part_6;
        let extra_pythonpath = part_7;
        let env_overlay = {
            let new_8 = NewDict::default();
            new_8.put(text("HERMES_HOME"), hermes_home.clone());
            new_8
                .all(
                    &call(
                        world,
                        "builtins:dict",
                        Args::new([world
                            .look_up("hermes_cli.gateway_windows:_GATEWAY_ENV")
                            .await?]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_8.put(
                text("VIRTUAL_ENV"),
                call(
                    world,
                    "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                    Args::new([venv_dir.clone()]),
                )
                .await?,
            );
            new_8.done()
        };
        call(
            world,
            "hermes_cli.gateway_windows:_prepend_pythonpath",
            Args::new([
                env_overlay.clone(),
                list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_12 = Vec::new();
                            all_12.push(project_root.clone());
                            all_12.extend(world.items(&extra_pythonpath).await?);
                            all_12
                        }),
                    )
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let p = thing_11;
                        all_9.push(
                            call(
                                world,
                                "hermes_cli.gateway_windows:_preserve_hermes_home_path",
                                Args::new([p.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_9
                }),
            ]),
        )
        .await?;
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.gateway_windows:_gateway_run_argv",
                Args::new([python_exe.clone(), profile_arg.clone()]),
            )
            .await?,
            working_dir.clone(),
            env_overlay.clone(),
        ]))
    })
}

/// `hermes_cli.gateway_windows:windowless_gateway_restart_spec`
fn windowless_gateway_restart_spec(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_argv = locals.take("run_argv");
        let home = locals.take("home");
        if !world.is_true(&run_argv).await?
            || (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
        {
            return Ok(Val::tuple([
                run_argv.clone(),
                text(""),
                NewDict::default().done(),
            ]));
        }
        let project_root = world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?;
        let mut hidden_console_python = Val::None;
        let mut venv_dir = Val::None;
        let mut extra_pythonpath = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_resolve_detached_python",
                    Args::new([item(world, &run_argv, &Val::Int(0)).await?]),
                )
                .await?,
            )
            .await?;
            hidden_console_python = part_2;
            venv_dir = part_3;
            extra_pythonpath = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        run_argv.clone(),
                        text(""),
                        NewDict::default().done(),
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
        let mut hermes_home = Val::None;
        let mut done_6 = block(async {
            hermes_home = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:Path",
                            Args::new([{
                                let first_7 = home.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    call(
                                        world,
                                        "hermes_cli.gateway_windows:_hermes_home",
                                        Args::default(),
                                    )
                                    .await?
                                }
                            }]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_6 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    hermes_home = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let env_overlay = {
            let new_9 = NewDict::default();
            new_9.put(text("PYTHONIOENCODING"), text("utf-8"));
            new_9.put(text("HERMES_GATEWAY_DETACHED"), text("1"));
            new_9.put(
                text("VIRTUAL_ENV"),
                call(world, "builtins:str", Args::new([venv_dir.clone()])).await?,
            );
            new_9.done()
        };
        if world.is_true(&hermes_home).await? {
            put_item(
                world,
                &env_overlay,
                &text("HERMES_HOME"),
                hermes_home.clone(),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway_windows:_prepend_pythonpath",
            Args::new([
                env_overlay.clone(),
                list({
                    let mut all_10 = Vec::new();
                    all_10.push(
                        call(world, "builtins:str", Args::new([project_root.clone()])).await?,
                    );
                    all_10.extend(world.items(&extra_pythonpath).await?);
                    all_10
                }),
            ]),
        )
        .await?;
        Ok(Val::tuple([
            list({
                let mut all_11 = Vec::new();
                all_11.push(hidden_console_python.clone());
                all_11.extend(
                    world
                        .items(
                            &item(
                                world,
                                &run_argv,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_11
            }),
            call(
                world,
                "hermes_cli.gateway_windows:_stable_gateway_working_dir",
                Args::new([project_root.clone()]),
            )
            .await?,
            env_overlay.clone(),
        ]))
    })
}

/// `hermes_cli.gateway_windows:_spawn_detached`
fn spawn_detached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_build_gateway_argv",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let argv = Shared::of(part_1);
        let working_dir = Shared::of(part_2);
        let env_overlay = part_3;
        let gateway_child_env = world
            .look_up("terminal_backends.local:gateway_child_env")
            .await?;
        let target = if !home.is_none() {
            home.clone()
        } else {
            call(
                world,
                "hermes_cli.gateway_windows:_hermes_home",
                Args::default(),
            )
            .await?
        };
        let env = Shared::of({
            let new_4 = NewDict::default();
            new_4
                .all(
                    &world
                        .call(&gateway_child_env, "__call__", Args::new([target.clone()]))
                        .await?,
                    world,
                )
                .await?;
            new_4.all(&env_overlay, world).await?;
            new_4.done()
        });
        let log_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway_windows:_hermes_home",
                Args::default(),
            )
            .await?,
            &text("logs"),
        )
        .await?;
        world
            .call(
                &log_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let stray_log = Shared::of(op(world, Op::Div, &log_dir, &text("gateway-stdio.log")).await?);
        let popen = world.closure(
            "hermes_cli.gateway_windows:_spawn_detached.<locals>._popen",
            &[],
            spawn_detached_popen,
            vec![
                Param {
                    name: "breakaway",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "flags",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("argv", &argv),
                ("env", &env),
                ("stray_log", &stray_log),
                ("working_dir", &working_dir),
            ],
        );
        let mut proc = Val::None;
        let mut done_5 = block(async {
            proc = world
                .call(
                    &popen,
                    "__call__",
                    Args::new([
                        text("1"),
                        call(
                            world,
                            "hermes_cli.gateway_windows:windows_detach_flags",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?;
            let new_6 = Val::Bool(false);
            put_item(
                world,
                &world
                    .look_up("hermes_cli.gateway_windows:_LAST_SPAWN_BREAKAWAY_FALLBACK")
                    .await?,
                &text("fallback"),
                new_6,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_5 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_7.clone());
                done_5 = block(async {
let mut error_code = call(world, "builtins:getattr", Args::new([exc.clone(), text("winerror"), Val::None])).await?;
if error_code.is_none() {
error_code = world.get(&exc, "errno").await?;
}
world.call(&world.look_up("hermes_cli.gateway_windows:logger").await?, "warning", Args::new([text("Gateway breakaway spawn failed (error=%s); retrying without CREATE_BREAKAWAY_FROM_JOB"), error_code.clone()])).await?;
proc = world.call(&popen, "__call__", Args::new([text("0"), call(world, "hermes_cli.gateway_windows:windows_detach_flags_without_breakaway", Args::default()).await?])).await?;
let new_8 = Val::Bool(true);
put_item(world, &world.look_up("hermes_cli.gateway_windows:_LAST_SPAWN_BREAKAWAY_FALLBACK").await?, &text("fallback"), new_8).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.get(&proc, "pid").await
    })
}

/// `hermes_cli.gateway_windows:_spawn_detached.<locals>._popen`
fn spawn_detached_popen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let breakaway = locals.take("breakaway");
        let flags = locals.take("flags");
        let argv = locals.shared("argv");
        let env = locals.shared("env");
        let stray_log = locals.shared("stray_log");
        let working_dir = locals.shared("working_dir");
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([stray_log.get(), text("ab")]).with("buffering", Val::Int(0)),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let log_fh = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:Popen",
                    Args::new([argv.get()])
                        .with("cwd", working_dir.get())
                        .with("env", {
                            let new_4 = NewDict::default();
                            new_4.all(&env.get(), world).await?;
                            new_4.put(
                                world
                                    .look_up(
                                        "hermes_cli.gateway_windows:_WINDOWS_GATEWAY_BREAKAWAY_ENV",
                                    )
                                    .await?,
                                breakaway.clone(),
                            );
                            new_4.done()
                        })
                        .with("creationflags", flags.clone())
                        .with("close_fds", Val::Bool(true))
                        .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                        .with("stdout", log_fh.clone())
                        .with("stderr", log_fh.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_stdin_is_interactive`
fn stdin_is_interactive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let isatty = locals.take("isatty");
        let console_mode_ok = locals.take("console_mode_ok");
        Ok({
            let first_1 = isatty.clone();
            if world.is_true(&first_1).await? {
                Val::Bool(!matches!(console_mode_ok.clone(), Val::Bool(false)))
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.gateway_windows:_stdout_isatty`
fn stdout_isatty(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = Val::Bool(!world.look_up("sys:stdout").await?.is_none());
            if world.is_true(&first_1).await? {
                call(world, "sys:stdout.isatty", Args::default()).await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.gateway_windows:_stdin_console_mode_ok`
fn stdin_console_mode_ok(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let kernel32 = world
            .get(&world.look_up("ctypes").await?, "windll.kernel32")
            .await?;
        let handle = world
            .call(&kernel32, "GetStdHandle", Args::new([Val::Int(-10)]))
            .await?;
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &kernel32,
                    "GetConsoleMode",
                    Args::new([
                        handle.clone(),
                        call(
                            world,
                            "ctypes:byref",
                            Args::new([call(world, "ctypes:c_ulong", Args::default()).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_console_can_answer`
fn console_can_answer(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_interactive_stdin = world
            .look_up("hermes_cli.setup:is_interactive_stdin")
            .await?;
        let is_noninteractive = world.look_up("hermes_cli.setup:is_noninteractive").await?;
        Ok({
            let first_2 = Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(&is_noninteractive, "__call__", Args::default())
                            .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "hermes_cli.gateway_windows:_stdout_isatty",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.gateway_windows:_stdin_is_interactive",
                            Args::default()
                                .with(
                                    "isatty",
                                    world
                                        .call(&is_interactive_stdin, "__call__", Args::default())
                                        .await?,
                                )
                                .with(
                                    "console_mode_ok",
                                    call(
                                        world,
                                        "hermes_cli.gateway_windows:_stdin_console_mode_ok",
                                        Args::default(),
                                    )
                                    .await?,
                                ),
                        )
                        .await?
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

/// `hermes_cli.gateway_windows:_install_choice_from_env`
fn install_choice_from_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let raw = call(world, "os:environ.get", Args::new([name.clone()])).await?;
        if raw.is_none() {
            return Ok(Val::None);
        }
        let value = world
            .call(
                &world.call(&raw, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &set(
                world,
                vec![text("1"), text("true"), text("yes"), text("y"), text("on")],
            )
            .await?,
            &value,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if contains(
            world,
            &set(
                world,
                vec![text("0"), text("false"), text("no"), text("n"), text("off")],
            )
            .await?,
            &value,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_prompt_install_choices`
fn prompt_install_choices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut start_now = locals.take("start_now");
        let mut start_on_login = locals.take("start_on_login");
        if start_now.is_none() {
            start_now = call(
                world,
                "hermes_cli.gateway_windows:_install_choice_from_env",
                Args::new([text("HERMES_GATEWAY_INSTALL_START_NOW")]),
            )
            .await?;
        }
        if start_on_login.is_none() {
            start_on_login = call(
                world,
                "hermes_cli.gateway_windows:_install_choice_from_env",
                Args::new([text("HERMES_GATEWAY_INSTALL_START_ON_LOGIN")]),
            )
            .await?;
        }
        if !start_now.is_none() && !start_on_login.is_none() {
            return Ok(Val::tuple([start_now.clone(), start_on_login.clone()]));
        }
        let prompt_yes_no = world.look_up("hermes_cli.setup:prompt_yes_no").await?;
        if start_now.is_none() {
            start_now = world
                .call(
                    &prompt_yes_no,
                    "__call__",
                    Args::new([
                        text("Start the gateway now after install?"),
                        Val::Bool(true),
                    ]),
                )
                .await?;
        }
        if start_on_login.is_none() {
            start_on_login = world.call(&prompt_yes_no, "__call__", Args::new([text("Start the gateway automatically on Windows login with a Scheduled Task?"), Val::Bool(true)])).await?;
        }
        Ok(Val::tuple([start_now.clone(), start_on_login.clone()]))
    })
}

/// `hermes_cli.gateway_windows:_report_already_running`
fn report_already_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let running_pids = locals.take("running_pids");
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✓ Gateway already running (PID: ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([call(
                                world,
                                "builtins:map",
                                Args::new([world.name("builtins:str")?, running_pids.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_start_or_report_running`
fn start_or_report_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut running_pids = locals.take("running_pids");
        let start_now = locals.take("start_now");
        if running_pids.is_none() {
            running_pids = call(
                world,
                "hermes_cli.gateway_windows:_gateway_pids",
                Args::default(),
            )
            .await?;
        }
        let retire_sessions_only_owner = world
            .look_up("hermes_cli.gateway_runtime_replace:retire_sessions_only_owner")
            .await?;
        if world.is_true(&running_pids).await?
            && !(world.is_true(&start_now).await?
                && world
                    .is_true(
                        &world
                            .call(&retire_sessions_only_owner, "__call__", Args::default())
                            .await?,
                    )
                    .await?)
        {
            call(
                world,
                "hermes_cli.gateway_windows:_report_already_running",
                Args::new([running_pids.clone()]),
            )
            .await?;
        } else {
            call(
                world,
                "hermes_cli.gateway_windows:_spawn_detached",
                Args::default(),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_report_gateway_start",
                Args::new([text("direct spawn")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_install_startup_fallback`
fn install_startup_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script_path = locals.take("script_path");
        let start_now = locals.take("start_now");
        let detail = locals.take("detail");
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("↻ Scheduled Task install blocked (");
                shown_1 += &shown(
                    world,
                    &item(
                        world,
                        &world.call(&detail, "splitlines", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(") — using Startup folder fallback");
                Val::from(shown_1)
            }]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(world, "builtins:print", Args::new([text("⚠ Scheduled Task is still registered — skipped the Startup fallback to avoid a duplicate autostart.")])).await?;
            call(world, "builtins:print", Args::new([text("  If that task is disabled or broken, run 'hermes gateway uninstall', then install again.")])).await?;
        } else {
            let entry = call(
                world,
                "hermes_cli.gateway_windows:_install_startup_entry",
                Args::new([script_path.clone()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("✓ Installed Windows login item: ");
                    shown_2 += &shown(world, &entry, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("  Task script: ");
                shown_3 += &shown(world, &script_path, ' ', "").await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        let running_pids = call(
            world,
            "hermes_cli.gateway_windows:_gateway_pids",
            Args::default(),
        )
        .await?;
        if world.is_true(&running_pids).await? || world.is_true(&start_now).await? {
            call(
                world,
                "hermes_cli.gateway_windows:_start_or_report_running",
                Args::new([running_pids.clone()]).with("start_now", start_now.clone()),
            )
            .await?;
        } else {
            let profile_arg = world.look_up("hermes_cli.gateway:_profile_arg").await?;
            let profile_arg_2 = world
                .call(&profile_arg, "__call__", Args::default())
                .await?;
            let start_cmd = if world.is_true(&profile_arg_2).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("hermes ");
                    shown_4 += &shown(world, &profile_arg_2, ' ', "").await?;
                    shown_4.push_str(" gateway start");
                    Val::from(shown_4)
                }
            } else {
                text("hermes gateway start")
            };
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "ℹ Startup fallback installed; gateway not started now.",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  Start manually with: ");
                    shown_5 += &shown(world, &start_cmd, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway_windows:_print_next_steps",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_offer_elevated_install`
fn offer_elevated_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let headline = locals.take("headline");
        let force = locals.take("force");
        let start_now = locals.take("start_now");
        let start_on_login = locals.take("start_on_login");
        let prompt_yes_no = world.look_up("hermes_cli.setup:prompt_yes_no").await?;
        call(world, "builtins:print", Args::new([headline.clone()])).await?;
        call(world, "builtins:print", Args::new([text("  UAC is Windows' admin approval prompt; it is needed to create/update the Scheduled Task.")])).await?;
        if world
            .is_true(
                &world
                    .call(
                        &prompt_yes_no,
                        "__call__",
                        Args::new([text("  Open the UAC prompt now?"), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_launch_elevated_install",
                        Args::default()
                            .with("force", force.clone())
                            .with("start_now", start_now.clone())
                            .with("start_on_login", start_on_login.clone()),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("✓ Launched elevated Hermes gateway install prompt.")]),
                )
                .await?;
                if world.is_true(&start_now).await? {
                    call(world, "builtins:print", Args::new([text("  Approve the Windows UAC prompt; the elevated install will start the gateway afterwards.")])).await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "  Approve the Windows UAC prompt, then run: hermes gateway status",
                        )]),
                    )
                    .await?;
                }
                return Ok(Val::Bool(true));
            }
            call(world, "builtins:print", Args::new([text("⚠ Falling back to Startup folder because elevation was unavailable or cancelled.")])).await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text("  Skipped elevation. Falling back to Startup folder.")]),
            )
            .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_windows:install`
fn install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let mut start_now = locals.take("start_now");
        let mut start_on_login = locals.take("start_on_login");
        let elevated_handoff = locals.take("elevated_handoff");
        let mut offer_elevation = locals.take("offer_elevation");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_prompt_install_choices",
                Args::new([start_now.clone(), start_on_login.clone()]),
            )
            .await?,
        )
        .await?;
        start_now = part_1;
        start_on_login = part_2;
        offer_elevation = {
            let first_3 = offer_elevation.clone();
            if world.is_true(&first_3).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:_console_can_answer",
                    Args::default(),
                )
                .await?
            } else {
                first_3
            }
        };
        if !world.is_true(&start_on_login).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("ℹ Skipped Windows login auto-start install.")]),
            )
            .await?;
            if world.is_true(&start_now).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:_start_or_report_running",
                    Args::default(),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "ℹ Gateway not started and no auto-start service installed.",
                    )]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "  Run in the foreground later with: hermes gateway run",
                    )]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        let task_name = call(
            world,
            "hermes_cli.gateway_windows:get_task_name",
            Args::default(),
        )
        .await?;
        let mut script_path = Val::None;
        let mut done_4 = block(async {
            script_path = call(
                world,
                "hermes_cli.gateway_windows:_write_task_script",
                Args::default(),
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
                &world
                    .look_up("hermes_cli.gateway_windows:AliasUnavailable")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("✗ Gateway auto-start not installed. ");
                            shown_6 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                    if world.is_true(&start_now).await? {
                        call(
                            world,
                            "hermes_cli.gateway_windows:_start_or_report_running",
                            Args::default(),
                        )
                        .await?;
                    }
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_7 = block(async {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_startup_staging_path",
                        Args::default(),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                done_7 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&force).await? {
            let remove_legacy_launchers = world
                .look_up("hermes_cli.gateway_windows_legacy:remove_legacy_launchers")
                .await?;
            world
                .call(&remove_legacy_launchers, "__call__", Args::default())
                .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_is_running_as_admin",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            && !world.is_true(&elevated_handoff).await?
        {
            if world.is_true(&offer_elevation).await? && world.is_true(&call(world, "hermes_cli.gateway_windows:_offer_elevated_install", Args::new([text("↻ Scheduled Task install may need administrator approval on this Windows account."), force.clone(), start_now.clone(), start_on_login.clone()])).await?).await? {
return Ok(Val::None);
}
            call(
                world,
                "hermes_cli.gateway_windows:_install_startup_fallback",
                Args::new([
                    script_path.clone(),
                    start_now.clone(),
                    text("administrator approval was not used"),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let [part_9, part_10] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_install_scheduled_task",
                Args::new([task_name.clone(), script_path.clone()]),
            )
            .await?,
        )
        .await?;
        let ok_ = part_9;
        let detail = part_10;
        if world.is_true(&ok_).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("✓ ");
                    shown_11 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_12 = String::new();
                    shown_12.push_str("  Task script: ");
                    shown_12 += &shown(world, &script_path, ' ', "").await?;
                    Val::from(shown_12)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("ℹ Gateway auto-start installed for Windows login.")]),
            )
            .await?;
            let [part_13, part_14] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_remove_startup_entries",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            let done = part_13;
            let warnings = part_14;
            let mut message = Val::None;
            let mut each_15 = Each::of(world, &done).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                message = thing_16;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17.push_str("✓ ");
                        shown_17 += &shown(world, &message, ' ', "").await?;
                        Val::from(shown_17)
                    }]),
                )
                .await?;
            }
            let mut each_18 = Each::of(world, &warnings).await?;
            while let Some(thing_19) = each_18.next(world).await? {
                message = thing_19;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_20 = String::new();
                        shown_20.push_str("⚠ ");
                        shown_20 += &shown(world, &message, ' ', "").await?;
                        Val::from(shown_20)
                    }]),
                )
                .await?;
            }
            if world.is_true(&start_now).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:_start_or_report_running",
                    Args::default(),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("ℹ Gateway not started now.")]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  Start manually with: hermes gateway start")]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.gateway_windows:_print_next_steps",
                Args::default(),
            )
            .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_is_access_denied",
                    Args::new([detail.clone()]),
                )
                .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_is_running_as_admin",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            && world.is_true(&offer_elevation).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_offer_elevated_install",
                        Args::new([
                            {
                                let mut shown_21 = String::new();
                                shown_21.push_str(
                                    "↻ Scheduled Task install needs administrator approval (",
                                );
                                shown_21 += &shown(
                                    world,
                                    &item(
                                        world,
                                        &world.call(&detail, "splitlines", Args::default()).await?,
                                        &Val::Int(0),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_21.push_str(")");
                                Val::from(shown_21)
                            },
                            force.clone(),
                            start_now.clone(),
                            start_on_login.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_should_fall_back",
                    Args::new([Val::Int(1), detail.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway_windows:_install_startup_fallback",
                Args::new([script_path.clone(), start_now.clone(), detail.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([{
                    let mut shown_22 = String::new();
                    shown_22.push_str("Windows gateway install failed: ");
                    shown_22 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_22)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.gateway_windows:_live_gateway_pids`
fn live_gateway_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let all_profiles = locals.take("all_profiles");
        let home = locals.take("home");
        let pid_filter = locals.take("pid_filter");
        let mut pids = Val::None;
        if !home.is_none() {
            let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            let pid = world
                .call(
                    &get_running_pid,
                    "__call__",
                    Args::new([op(world, Op::Div, &home, &text("gateway.pid")).await?])
                        .with("cleanup_stale", Val::Bool(false)),
                )
                .await?;
            pids = if world.is_true(&pid).await? {
                list(vec![pid.clone()])
            } else {
                list(vec![])
            };
        } else {
            let find_gateway_pids = world
                .look_up("hermes_cli.gateway:find_gateway_pids")
                .await?;
            pids = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &find_gateway_pids,
                        "__call__",
                        Args::default().with("all_profiles", all_profiles.clone()),
                    )
                    .await?]),
            )
            .await?;
        }
        Ok(if !pid_filter.is_none() {
            call(
                world,
                "builtins:list",
                Args::new([world
                    .call(&pid_filter, "__call__", Args::new([pids.clone()]))
                    .await?]),
            )
            .await?
        } else {
            pids.clone()
        })
    })
}

/// `hermes_cli.gateway_windows:_confirm_gateway_stable`
fn confirm_gateway_stable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let initial_pids = locals.take("initial_pids");
        let confirm_s = locals.take("confirm_s");
        let interval_s = locals.take("interval_s");
        let all_profiles = locals.take("all_profiles");
        let home = locals.take("home");
        let pid_filter = locals.take("pid_filter");
        if ordered(world, &confirm_s, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(initial_pids.clone());
        }
        let mut pids = initial_pids.clone();
        let confirm_deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &confirm_s,
        )
        .await?;
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &confirm_deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(world, "time:sleep", Args::new([interval_s.clone()])).await?;
            pids = call(
                world,
                "hermes_cli.gateway_windows:_live_gateway_pids",
                Args::new([all_profiles.clone(), home.clone(), pid_filter.clone()]),
            )
            .await?;
            if !world.is_true(&pids).await? {
                return Ok(list(vec![]));
            }
        }
        Ok(pids.clone())
    })
}

/// `hermes_cli.gateway_windows:_wait_for_gateway_ready`
fn wait_for_gateway_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_s = locals.take("timeout_s");
        let interval_s = locals.take("interval_s");
        let confirm_s = locals.take("confirm_s");
        let all_profiles = locals.take("all_profiles");
        let home = locals.take("home");
        let pid_filter = locals.take("pid_filter");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout_s,
        )
        .await?;
        let mut confirmed = Val::None;
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let pids = call(
                world,
                "hermes_cli.gateway_windows:_live_gateway_pids",
                Args::new([all_profiles.clone(), home.clone(), pid_filter.clone()]),
            )
            .await?;
            if world.is_true(&pids).await? {
                confirmed = call(
                    world,
                    "hermes_cli.gateway_windows:_confirm_gateway_stable",
                    Args::new([pids.clone(), confirm_s.clone(), interval_s.clone()])
                        .with("all_profiles", all_profiles.clone())
                        .with("home", home.clone())
                        .with("pid_filter", pid_filter.clone()),
                )
                .await?;
                if world.is_true(&confirmed).await? {
                    return Ok(confirmed.clone());
                }
                continue;
            }
            call(world, "time:sleep", Args::new([interval_s.clone()])).await?;
        }
        Ok(list(vec![]))
    })
}

/// `hermes_cli.gateway_windows:_start_attestation_path`
fn start_attestation_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        world
            .call(
                &if !home.is_none() {
                    home.clone()
                } else {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_hermes_home",
                        Args::default(),
                    )
                    .await?
                },
                "joinpath",
                Args::default()
                    .all(
                        &world
                            .look_up("hermes_cli.gateway_windows:_START_ATTESTATION_RELATIVE")
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:_write_start_attestation`
fn write_start_attestation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let via = locals.take("via");
        let home = locals.take("home");
        let mut done_1 = block(async {
            let path = call(
                world,
                "hermes_cli.gateway_windows:_start_attestation_path",
                Args::new([home.clone()]),
            )
            .await?;
            world
                .call(
                    &world.get(&path, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            let process_create_time = world
                .look_up("hermes_cli.process_identity:_process_create_time")
                .await?;
            let payload = {
                let new_2 = NewDict::default();
                new_2.put(
                    text("pids"),
                    list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &pids).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            all_3.push(call(world, "builtins:int", Args::new([p.clone()])).await?);
                        }
                        all_3
                    }),
                );
                new_2.put(text("via"), via.clone());
                new_2.put(
                    text("ts"),
                    world
                        .call(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.gateway_windows:datetime").await?,
                                    "now",
                                    Args::new([world
                                        .look_up("hermes_cli.gateway_windows:UTC")
                                        .await?]),
                                )
                                .await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                );
                new_2.put(
                    text("generation"),
                    world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                );
                new_2.done()
            };
            let create_times = {
                let new_6 = NewDict::default();
                let mut each_7 = Each::of(world, &pids).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let p = thing_8;
                    new_6.put(
                        call(
                            world,
                            "builtins:str",
                            Args::new([call(world, "builtins:int", Args::new([p.clone()])).await?]),
                        )
                        .await?,
                        world
                            .call(
                                &process_create_time,
                                "__call__",
                                Args::new([
                                    call(world, "builtins:int", Args::new([p.clone()])).await?
                                ]),
                            )
                            .await?,
                    );
                }
                new_6.done()
            };
            put_item(world, &payload, &text("create_times"), {
                let new_9 = NewDict::default();
                let mut each_10 = Each::of(
                    world,
                    &world.call(&create_times, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let k = part_12;
                    let v = part_13;
                    if !!v.is_none() {
                        continue;
                    }
                    new_9.put(k.clone(), v.clone());
                }
                new_9.done()
            })
            .await?;
            let tmp = world
                .call(&path, "with_suffix", Args::new([text(".json.tmp")]))
                .await?;
            world
                .call(
                    &tmp,
                    "write_text",
                    Args::new([call(world, "json:dumps", Args::new([payload.clone()])).await?])
                        .with("encoding", text("utf-8")),
                )
                .await?;
            world
                .call(&tmp, "replace", Args::new([path.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway_windows:logger").await?,
                            "debug",
                            Args::new([text("Failed to write gateway start attestation")])
                                .with("exc_info", error_14.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_clear_start_attestation`
fn clear_start_attestation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_start_attestation_path",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.gateway_windows:_attestation_within_horizon`
fn attestation_within_horizon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let mut done_1 = block(async {
            let mut ts = if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &world.look_up("hermes_cli.gateway_windows:datetime").await?,
                        "fromisoformat",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &data, &text("ts")).await?]),
                        )
                        .await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            if ts.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if world.get(&ts, "tzinfo").await?.is_none() {
                ts = world
                    .call(
                        &ts,
                        "replace",
                        Args::default().with(
                            "tzinfo",
                            world.look_up("hermes_cli.gateway_windows:UTC").await?,
                        ),
                    )
                    .await?;
            }
            let age = op(
                world,
                Op::Sub,
                &call(world, "time:time", Args::default()).await?,
                &world.call(&ts, "timestamp", Args::default()).await?,
            )
            .await?;
            return Ok(Flow::Return(Val::Bool('compare: {
                let side_4 = negative(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_windows:_ATTESTATION_CLOCK_SLACK_S")
                        .await?,
                )
                .await?;
                let side_2 = age.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = world
                    .look_up("hermes_cli.gateway_windows:START_ATTESTATION_MAX_AGE_S")
                    .await?;
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.gateway_windows:_attestation_generation`
fn attestation_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&data, "get", Args::new([text("generation")]))
                            .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &data, &text("generation")).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_windows:_consume_start_attestation`
fn consume_start_attestation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        let home = locals.take("home");
        if equal(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_attestation_generation",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:_read_start_attestation",
                    Args::new([home.clone()]),
                )
                .await?]),
            )
            .await?,
            &generation,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.gateway_windows:_clear_start_attestation",
                Args::new([home.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_read_start_attestation`
fn read_start_attestation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway_windows:_start_attestation_path",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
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
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.gateway_windows:_attested_pids_from`
fn attested_pids_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let pids = world.call(&data, "get", Args::new([text("pids")])).await?;
        if !(world
            .is_instance(&pids, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_1 = true;
                let mut each_3 = Each::of(world, &pids).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !((is_same(
                        &call(world, "builtins:type", Args::new([p.clone()])).await?,
                        &world.name("builtins:int")?,
                    )) && (ordered(world, &p, &Val::Int(0), std::cmp::Ordering::is_gt)
                        .await?))
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(list(vec![]));
        }
        call(world, "builtins:list", Args::new([pids.clone()])).await
    })
}

/// `hermes_cli.gateway_windows:_attested_create_time`
fn attested_create_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let pid = locals.take("pid");
        let times = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("create_times")]))
                .await?
        } else {
            Val::None
        };
        let value = if world
            .is_instance(&times, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &times,
                    "get",
                    Args::new([call(world, "builtins:str", Args::new([pid.clone()])).await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(
            if contains(
                world,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                &call(world, "builtins:type", Args::new([value.clone()])).await?,
            )
            .await?
            {
                call(world, "builtins:float", Args::new([value.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_windows:_attested_pid_exited_cleanly`
fn attested_pid_exited_cleanly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let home = locals.take("home");
        let mut data = Val::None;
        let mut done_1 = block(async {
            let get_lifecycle_sentinel_path = world
                .look_up("gateway.lifecycle_ledger:get_lifecycle_sentinel_path")
                .await?;
            let sentinel = world
                .call(
                    &get_lifecycle_sentinel_path,
                    "__call__",
                    Args::new([if !home.is_none() {
                        home.clone()
                    } else {
                        call(
                            world,
                            "hermes_cli.gateway_windows:_hermes_home",
                            Args::default(),
                        )
                        .await?
                    }]),
                )
                .await?;
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &sentinel,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(!create_time.is_none())));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(!create_time.is_none()));
        }
        if !create_time.is_none() {
            if !equal(
                world,
                &world.call(&data, "get", Args::new([text("pid")])).await?,
                &pid,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
            let sentinel_birth = world
                .call(&data, "get", Args::new([text("create_time")]))
                .await?;
            if (contains(
                world,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                &call(world, "builtins:type", Args::new([sentinel_birth.clone()])).await?,
            )
            .await?)
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:float", Args::new([sentinel_birth.clone()]))
                                .await?,
                            &create_time,
                        )
                        .await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.gateway_windows:_CREATE_TIME_TOLERANCE_S")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(
            (equal(
                world,
                &world.call(&data, "get", Args::new([text("phase")])).await?,
                &text("exited"),
            )
            .await?)
                && (equal(
                    world,
                    &world.call(&data, "get", Args::new([text("pid")])).await?,
                    &pid,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.gateway_windows:_attested_dead`
fn attested_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attested = locals.take("attested");
        let current_pids = locals.take("current_pids");
        let data = locals.take("data");
        let home = locals.take("home");
        Ok(Val::Bool(
            !world.is_true(&current_pids).await?
                && !({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &attested).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let pid = thing_4;
                        if (world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.gateway_windows:_attested_pid_exited_cleanly",
                                    Args::new([
                                        pid.clone(),
                                        call(
                                            world,
                                            "hermes_cli.gateway_windows:_attested_create_time",
                                            Args::new([data.clone(), pid.clone()]),
                                        )
                                        .await?,
                                        home.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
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

/// `hermes_cli.gateway_windows:attested_death_generation`
fn attested_death_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_pids = locals.take("current_pids");
        let home = locals.take("home");
        let data = call(
            world,
            "hermes_cli.gateway_windows:_read_start_attestation",
            Args::new([home.clone()]),
        )
        .await?;
        let attested = call(
            world,
            "hermes_cli.gateway_windows:_attested_pids_from",
            Args::new([data.clone()]),
        )
        .await?;
        if !world.is_true(&attested).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_attestation_within_horizon",
                        Args::new([data.clone()]),
                    )
                    .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_attested_dead",
                        Args::new([
                            attested.clone(),
                            current_pids.clone(),
                            data.clone(),
                            home.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway_windows:_attestation_generation",
            Args::new([data.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:check_start_attestation`
fn check_start_attestation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut current_pids = locals.take("current_pids");
        let data = call(
            world,
            "hermes_cli.gateway_windows:_read_start_attestation",
            Args::default(),
        )
        .await?;
        if data.is_none() {
            return Ok(Val::None);
        }
        let attested = call(
            world,
            "hermes_cli.gateway_windows:_attested_pids_from",
            Args::new([data.clone()]),
        )
        .await?;
        if !world.is_true(&attested).await? {
            call(
                world,
                "hermes_cli.gateway_windows:_clear_start_attestation",
                Args::default(),
            )
            .await?;
            return Ok(Val::None);
        }
        if current_pids.is_none() {
            let mut done_1 = block(async {
                let find_gateway_pids = world
                    .look_up("hermes_cli.gateway:find_gateway_pids")
                    .await?;
                current_pids = call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(&find_gateway_pids, "__call__", Args::default())
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::None));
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
        call(
            world,
            "hermes_cli.gateway_windows:_clear_start_attestation",
            Args::default(),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_attested_dead",
                    Args::new([attested.clone(), current_pids.clone(), data.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway_windows:_format_attestation_warning",
            Args::new([attested.clone(), data.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_format_attestation_warning`
fn format_attestation_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attested = locals.take("attested");
        let data = locals.take("data");
        let via = {
            let first_1 = world.call(&data, "get", Args::new([text("via")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("direct spawn")
            }
        };
        let ts = {
            let first_2 = world.call(&data, "get", Args::new([text("ts")])).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("unknown time")
            }
        };
        let lines = list(vec![
            {
                let mut shown_3 = String::new();
                shown_3.push_str("⚠ The previous gateway start (");
                shown_3 += &shown(world, &via, ' ', "").await?;
                shown_3.push_str(", ");
                shown_3 += &shown(world, &ts, ' ', "").await?;
                shown_3.push_str(") reported success, but the process (PID ");
                shown_3 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([call(
                                world,
                                "builtins:map",
                                Args::new([world.name("builtins:str")?, attested.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(") died without a clean shutdown record.");
                Val::from(shown_3)
            },
            text(
                "  This usually means the shell that ran `hermes gateway start` was inside a Windows Job Object that killed the gateway on exit (#91675).",
            ),
        ]);
        let hint = call(world, "hermes_cli.gateway_windows:_task_run_hint", Args::new([text("  Recovery: schtasks /Run /TN {}   (Task Scheduler starts the gateway outside any Job Object)")])).await?;
        if world.is_true(&hint).await? {
            world
                .call(&lines, "append", Args::new([hint.clone()]))
                .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.gateway_windows:_task_run_hint`
fn task_run_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fmt = locals.take("fmt");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:is_task_registered",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(
                    world
                        .call(
                            &fmt,
                            "format",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway_windows:get_task_name",
                                Args::default(),
                            )
                            .await?]),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_print_task_run_hint`
fn print_task_run_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fmt = locals.take("fmt");
        let hint = call(
            world,
            "hermes_cli.gateway_windows:_task_run_hint",
            Args::new([fmt.clone()]),
        )
        .await?;
        if world.is_true(&hint).await? {
            call(world, "builtins:print", Args::new([hint.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_print_start_attestation_warning`
fn print_start_attestation_warning(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut warning = Val::None;
        let mut done_1 = block(async {
            warning = call(
                world,
                "hermes_cli.gateway_windows:check_start_attestation",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&warning).await? {
            call(world, "builtins:print", Args::new([warning.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_report_gateway_start`
fn report_gateway_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let via = locals.take("via");
        let pids = call(
            world,
            "hermes_cli.gateway_windows:_wait_for_gateway_ready",
            Args::default(),
        )
        .await?;
        if world.is_true(&pids).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("✓ Gateway started via ");
                    shown_1 += &shown(world, &via, ' ', "").await?;
                    shown_1.push_str(" (PID: ");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([call(
                                    world,
                                    "builtins:map",
                                    Args::new([world.name("builtins:str")?, pids.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.gateway_windows:_LAST_SPAWN_BREAKAWAY_FALLBACK",
                                )
                                .await?,
                            "get",
                            Args::new([text("fallback")]),
                        )
                        .await?,
                )
                .await?
            {
                call(world, "builtins:print", Args::new([text("⚠ The gateway could not break away from this shell's Job Object; it may be killed when this shell exits.")])).await?;
                call(
                    world,
                    "hermes_cli.gateway_windows:_print_task_run_hint",
                    Args::new([text("  If it dies, start it with: schtasks /Run /TN {}")]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.gateway_windows:_write_start_attestation",
                Args::new([pids.clone(), via.clone()]),
            )
            .await?;
        } else {
            call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("✗ Gateway start via ");
shown_2 += &shown(world, &via, ' ', "").await?;
shown_2.push_str(" FAILED — no stable gateway process detected within the verification window.");
Val::from(shown_2) }])).await?;
            call(world, "builtins:print", Args::new([text("  (The process may have been created and then killed — e.g. by a parent Job Object, #91675.)")])).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  Check the log for startup errors:\n    type ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("\\logs\\gateway.log\n    type ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("\\logs\\gateway-stdio.log");
                    Val::from(shown_3)
                }]),
            )
            .await?;
            call(world, "hermes_cli.gateway_windows:_print_task_run_hint", Args::new([text("  Recovery: schtasks /Run /TN {}   (starts the gateway outside any Job Object)")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_print_next_steps`
fn print_next_steps(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:print",
            Args::new([text(
                "\nNext steps:\n  hermes gateway status                      # Check status",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  type ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_hermes_home",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\\logs\\gateway.log       # View logs");
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:uninstall`
fn uninstall(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.gateway_windows:get_task_name",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:get_task_script_path",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        let task_name = part_1;
        let script_path = part_2;
        let mut scheduled_task_removed = Val::Bool(false);
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let [part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_exec_schtasks",
                    Args::new([list(vec![
                        text("/Delete"),
                        text("/F"),
                        text("/TN"),
                        task_name.clone(),
                    ])]),
                )
                .await?,
            )
            .await?;
            let code_ = part_3;
            let _out = part_4;
            let err = part_5;
            let detail = world.call(&err, "strip", Args::default()).await?;
            if equal(world, &code_, &Val::Int(0)).await? {
                scheduled_task_removed = Val::Bool(true);
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("✓ Removed Scheduled Task ");
                        shown_6 += &shown(world, &task_name, 'r', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_is_access_denied",
                        Args::new([detail.clone()]),
                    )
                    .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_is_running_as_admin",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?)
            {
                let prompt_yes_no = world.look_up("hermes_cli.setup:prompt_yes_no").await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7
                            .push_str("↻ Scheduled Task uninstall needs administrator approval (");
                        shown_7 += &shown(
                            world,
                            &{
                                let first_8 = detail.clone();
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    text("access denied")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_7.push_str(")");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
                call(world, "builtins:print", Args::new([text("  UAC is Windows' admin approval prompt; it is needed to remove the Scheduled Task.")])).await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &prompt_yes_no,
                                "__call__",
                                Args::new([text("  Open the UAC prompt now?"), Val::Bool(false)]),
                            )
                            .await?,
                    )
                    .await?
                {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.gateway_windows:_launch_elevated_gateway_command",
                                Args::new([text("uninstall")]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text(
                                "✓ Launched elevated Hermes gateway uninstall prompt.",
                            )]),
                        )
                        .await?;
                        call(
                            world,
                            "builtins:print",
                            Args::new([text(
                                "  Approve the Windows UAC prompt, then run: hermes gateway status",
                            )]),
                        )
                        .await?;
                        return Ok(Val::Bool(true));
                    }
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "⚠ Elevated uninstall prompt was unavailable or cancelled.",
                        )]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("  Skipped elevation. Scheduled Task was not removed.")]),
                    )
                    .await?;
                }
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("⚠ schtasks /Delete returned code ");
                        shown_9 += &shown(world, &code_, ' ', "").await?;
                        shown_9.push_str(": ");
                        shown_9 += &shown(world, &detail, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            }
        }
        let decision_launcher_path = world
            .look_up("hermes_cli.gateway_windows_startup:decision_launcher_path")
            .await?;
        let mut each_10 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    call(
                        world,
                        "hermes_cli.gateway_windows:get_startup_entry_path",
                        Args::default(),
                    )
                    .await?,
                    text("Windows login item"),
                ]),
                Val::tuple([
                    call(
                        world,
                        "hermes_cli.gateway_windows:_legacy_startup_entry_path",
                        Args::default(),
                    )
                    .await?,
                    text("legacy Windows login item"),
                ]),
                Val::tuple([
                    call(
                        world,
                        "hermes_cli.gateway_windows:_startup_staging_path",
                        Args::default(),
                    )
                    .await?,
                    text("Windows login item staging file"),
                ]),
                Val::tuple([script_path.clone(), text("Task script")]),
                Val::tuple([
                    world
                        .call(&script_path, "with_suffix", Args::new([text(".vbs")]))
                        .await?,
                    text("Task launcher"),
                ]),
                Val::tuple([
                    world
                        .call(
                            &decision_launcher_path,
                            "__call__",
                            Args::new([script_path.clone()]),
                        )
                        .await?,
                    text("login item decision launcher"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13] = unpack(world, &thing_11).await?;
            let path = part_12;
            let label = part_13;
            let mut done_14 = block(async {
                world.call(&path, "unlink", Args::default()).await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("✓ Removed ");
                        shown_15 += &shown(world, &label, ' ', "").await?;
                        shown_15.push_str(": ");
                        shown_15 += &shown(world, &path, ' ', "").await?;
                        Val::from(shown_15)
                    }]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_16) = &done_14 {
                let error_16 = error_16.clone();
                if takes(world, &error_16, &world.name("builtins:FileNotFoundError")?).await? {
                    done_14 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_14? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let remove_legacy_launchers = world
            .look_up("hermes_cli.gateway_windows_legacy:remove_legacy_launchers")
            .await?;
        world
            .call(&remove_legacy_launchers, "__call__", Args::default())
            .await?;
        let lingering = {
            let first_17 = Val::Bool(!world.is_true(&scheduled_task_removed).await?);
            if world.is_true(&first_17).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?
            } else {
                first_17
            }
        };
        if world.is_true(&lingering).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_18 = String::new();
                    shown_18.push_str("⚠ Scheduled Task still registered: ");
                    shown_18 += &shown(world, &task_name, ' ', "").await?;
                    Val::from(shown_18)
                }]),
            )
            .await?;
        }
        Ok(Val::Bool(!world.is_true(&lingering).await?))
    })
}

/// `hermes_cli.gateway_windows:is_task_registered`
fn is_task_registered(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_exec_schtasks",
                Args::new([list(vec![
                    text("/Query"),
                    text("/TN"),
                    call(
                        world,
                        "hermes_cli.gateway_windows:get_task_name",
                        Args::default(),
                    )
                    .await?,
                ])]),
            )
            .await?,
        )
        .await?;
        let code_ = part_1;
        let _out = part_2;
        let _err = part_3;
        Ok(Val::Bool(equal(world, &code_, &Val::Int(0)).await?))
    })
}

/// `hermes_cli.gateway_windows:is_startup_entry_installed`
fn is_startup_entry_installed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:get_startup_entry_path",
                        Args::default(),
                    )
                    .await?,
                    "exists",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_legacy_startup_entry_path",
                            Args::default(),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.gateway_windows:_query_scheduled_task_xml`
fn query_scheduled_task_xml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_exec_schtasks",
                Args::new([list(vec![
                    text("/Query"),
                    text("/TN"),
                    task_name.clone(),
                    text("/XML"),
                ])]),
            )
            .await?,
        )
        .await?;
        let code_ = part_1;
        let out = part_2;
        let err = part_3;
        if (!equal(world, &code_, &Val::Int(0)).await?)
            || !(world
                .is_true(&world.call(&out, "strip", Args::default()).await?)
                .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.gateway_windows:logger").await?,
                    "debug",
                    Args::new([
                        text("Could not query Scheduled Task XML for %r: %s"),
                        task_name.clone(),
                        world
                            .call(
                                &{
                                    let first_4 = err.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        out.clone()
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.gateway_windows:registered_task_launchers`
fn registered_task_launchers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(list(vec![]));
        }
        let service_definition_launchers = world
            .look_up("hermes_cli.gateway_service_owner:service_definition_launchers")
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_exec_schtasks",
                Args::new([list(vec![
                    text("/Query"),
                    text("/FO"),
                    text("CSV"),
                    text("/NH"),
                ])])
                .with(
                    "timeout",
                    world
                        .look_up("hermes_cli.gateway_windows:_TASK_PROBE_TIMEOUT_S")
                        .await?,
                ),
            )
            .await?,
        )
        .await?;
        let mut code_ = part_1;
        let listing = part_2;
        let mut _err = part_3;
        let names = if equal(world, &code_, &Val::Int(0)).await? {
            call(
                world,
                "re:findall",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("^\"\\\\(");
                        shown_4 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_windows:_TASK_NAME_DEFAULT")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("[^\"\\\\]*)\"");
                        Val::from(shown_4)
                    },
                    listing.clone(),
                ])
                .with("flags", world.look_up("re:MULTILINE").await?),
            )
            .await?
        } else {
            list(vec![])
        };
        let mut launchers = list(vec![]);
        let mut each_5 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([names.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let name = thing_6;
            let [part_7, part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_exec_schtasks",
                    Args::new([list(vec![
                        text("/Query"),
                        text("/TN"),
                        name.clone(),
                        text("/XML"),
                    ])])
                    .with(
                        "timeout",
                        world
                            .look_up("hermes_cli.gateway_windows:_TASK_PROBE_TIMEOUT_S")
                            .await?,
                    ),
                )
                .await?,
            )
            .await?;
            code_ = part_7;
            let xml = part_8;
            _err = part_9;
            let leaves = {
                let first_10 = if equal(world, &code_, &Val::Int(0)).await? {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_task_xml_leaf_values",
                        Args::new([xml.clone()]),
                    )
                    .await?
                } else {
                    Val::None
                };
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    NewDict::default().done()
                }
            };
            let command = world
                .call(
                    &world
                        .call(
                            &leaves,
                            "get",
                            Args::new([text("Task/Actions/Exec/Command"), text("")]),
                        )
                        .await?,
                    "strip",
                    Args::new([text("\"")]),
                )
                .await?;
            launchers = change(
                world,
                Op::Add,
                &launchers,
                &world
                    .call(
                        &service_definition_launchers,
                        "__call__",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("\"");
                            shown_11 += &shown(world, &command, ' ', "").await?;
                            shown_11.push_str("\" ");
                            shown_11 += &shown(
                                world,
                                &world
                                    .call(
                                        &leaves,
                                        "get",
                                        Args::new([text("Task/Actions/Exec/Arguments"), text("")]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(launchers.clone())
    })
}

/// `hermes_cli.gateway_windows:_task_xml_leaf_values`
fn task_xml_leaf_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let xml = locals.take("xml");
        let safeet = world.look_up("defusedxml.ElementTree").await?;
        let defusedxmlexception = world
            .look_up("defusedxml.common:DefusedXmlException")
            .await?;
        let mut root = Val::None;
        let mut done_1 = block(async {
            root = world
                .call(&safeet, "fromstring", Args::new([xml.clone()]))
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
                    world.get(&safeet, "ParseError").await?,
                    defusedxmlexception.clone(),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let values = Shared::of({
            let new_3 = NewDict::default();
            new_3.put(
                text("Task@version"),
                world
                    .call(
                        &world.get(&root, "attrib").await?,
                        "get",
                        Args::new([text("version"), text("")]),
                    )
                    .await?,
            );
            new_3.done()
        });
        let visit = Shared::of(Val::None);
        visit.set(world.closure(
            "hermes_cli.gateway_windows:_task_xml_leaf_values.<locals>.visit",
            &[],
            task_xml_leaf_values_visit,
            vec![
                Param {
                    name: "element",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
            ],
            &[("values", &values), ("visit", &visit)],
        ));
        world
            .call(
                &visit.get(),
                "__call__",
                Args::new([root.clone(), Val::tuple([])]),
            )
            .await?;
        Ok(values.get())
    })
}

/// `hermes_cli.gateway_windows:_task_xml_leaf_values.<locals>.visit`
fn task_xml_leaf_values_visit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let element = locals.take("element");
        let path = locals.take("path");
        let values = locals.shared("values");
        let visit = locals.shared("visit");
        let current_path = Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&path).await?);
            all_1.push(
                item(
                    world,
                    &world
                        .call(
                            &world.get(&element, "tag").await?,
                            "rsplit",
                            Args::new([text("}"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
            );
            all_1
        });
        let children = call(world, "builtins:list", Args::new([element.clone()])).await?;
        if !world.is_true(&children).await? {
            let new_3 = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &{
                                let first_2 = world.get(&element, "text").await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            put_item(
                world,
                &values.get(),
                &world
                    .call(&text("/"), "join", Args::new([current_path.clone()]))
                    .await?,
                new_3,
            )
            .await?;
        }
        let mut each_4 = Each::of(world, &children).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let child = thing_5;
            world
                .call(
                    &visit.get(),
                    "__call__",
                    Args::new([child.clone(), current_path.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:compare_scheduled_task_drift`
fn compare_scheduled_task_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registered_xml = locals.take("registered_xml");
        let template_xml = locals.take("template_xml");
        let live = call(
            world,
            "hermes_cli.gateway_windows:_task_xml_leaf_values",
            Args::new([registered_xml.clone()]),
        )
        .await?;
        let want = call(
            world,
            "hermes_cli.gateway_windows:_task_xml_leaf_values",
            Args::new([template_xml.clone()]),
        )
        .await?;
        if live.is_none() || want.is_none() {
            return Ok(list(vec![]));
        }
        let missing = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway_windows:_TASK_DRIFT_LEAVES")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path = part_4;
                let label = part_5;
                if !((contains(world, &want, &path).await?)
                    && (!contains(world, &live, &path).await?))
                {
                    continue;
                }
                all_1.push(label.clone());
            }
            all_1
        });
        let differs = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway_windows:_TASK_DRIFT_LEAVES")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let path = part_9;
                let label = part_10;
                if !((contains(world, &want, &path).await?)
                    && (contains(world, &live, &path).await?)
                    && (!equal(
                        world,
                        &item(world, &live, &path).await?,
                        &item(world, &want, &path).await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(label.clone());
            }
            all_6
        });
        let drift = list(vec![]);
        if world.is_true(&missing).await? {
            world
                .call(
                    &drift,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("missing: ");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([missing.clone()]))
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
        world
            .call(
                &drift,
                "extend",
                Args::new([list({
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &differs).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let label = thing_14;
                        all_12.push({
                            let mut shown_15 = String::new();
                            shown_15 += &shown(world, &label, ' ', "").await?;
                            shown_15.push_str(" differs");
                            Val::from(shown_15)
                        });
                    }
                    all_12
                })]),
            )
            .await?;
        let live_logon = world
            .call(
                &live,
                "get",
                Args::new([world
                    .look_up("hermes_cli.gateway_windows:_TASK_LOGON_TYPE_LEAF")
                    .await?]),
            )
            .await?;
        if world.is_true(&live_logon).await?
            && (!equal(
                world,
                &live_logon,
                &world
                    .call(
                        &want,
                        "get",
                        Args::new([world
                            .look_up("hermes_cli.gateway_windows:_TASK_LOGON_TYPE_LEAF")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &drift,
                    "append",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("LogonType ");
                        shown_16 += &shown(world, &live_logon, ' ', "").await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?;
        }
        if !equal(
            world,
            &item(world, &live, &text("Task@version")).await?,
            &item(world, &want, &text("Task@version")).await?,
        )
        .await?
        {
            world
                .call(
                    &drift,
                    "append",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17.push_str("version ");
                        shown_17 += &shown(
                            world,
                            &item(world, &live, &text("Task@version")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_17.push_str(" vs ");
                        shown_17 += &shown(
                            world,
                            &item(world, &want, &text("Task@version")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_17)
                    }]),
                )
                .await?;
        }
        Ok(drift.clone())
    })
}

/// `hermes_cli.gateway_windows:scheduled_task_drift`
fn scheduled_task_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        let registered = call(
            world,
            "hermes_cli.gateway_windows:_query_scheduled_task_xml",
            Args::new([task_name.clone()]),
        )
        .await?;
        if registered.is_none() {
            return Ok(list(vec![]));
        }
        let template = call(
            world,
            "hermes_cli.gateway_windows:_build_scheduled_task_xml",
            Args::new([
                task_name.clone(),
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:get_task_script_path",
                            Args::default(),
                        )
                        .await?,
                        "with_suffix",
                        Args::new([text(".vbs")]),
                    )
                    .await?,
                call(
                    world,
                    "hermes_cli.gateway_windows:_resolve_task_user",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:compare_scheduled_task_drift",
            Args::new([registered.clone(), template.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_print_scheduled_task_drift`
fn print_scheduled_task_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        let drift = call(
            world,
            "hermes_cli.gateway_windows:scheduled_task_drift",
            Args::new([task_name.clone()]),
        )
        .await?;
        if world.is_true(&drift).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1
                        .push_str("⚠ Scheduled Task registration predates the current template (");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&text("; "), "join", Args::new([drift.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Repair: hermes gateway start  (or: hermes gateway install)",
                )]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:reconcile_scheduled_task`
fn reconcile_scheduled_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        let drift = call(
            world,
            "hermes_cli.gateway_windows:scheduled_task_drift",
            Args::new([task_name.clone()]),
        )
        .await?;
        if !world.is_true(&drift).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("↻ Repairing outdated Scheduled Task registration (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&text("; "), "join", Args::new([drift.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }]),
        )
        .await?;
        let mut script = Val::None;
        let mut done_2 = block(async {
            script = call(
                world,
                "hermes_cli.gateway_windows:task_launcher_script",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world
                    .look_up("hermes_cli.gateway_windows:AliasUnavailable")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("⚠ ");
                            shown_4 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_install_scheduled_task",
                Args::new([task_name.clone(), script.clone()]),
            )
            .await?,
        )
        .await?;
        let ok_ = part_5;
        let detail = part_6;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7 += &shown(
                    world,
                    &if world.is_true(&ok_).await? {
                        text("✓")
                    } else {
                        text("⚠")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" ");
                shown_7 += &shown(world, &detail, ' ', "").await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        if !world.is_true(&ok_).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("  Repair manually: hermes gateway install")]),
            )
            .await?;
        }
        Ok(ok_.clone())
    })
}

/// `hermes_cli.gateway_windows:is_installed`
fn is_installed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway_windows:is_task_registered",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_windows:is_startup_entry_installed",
                    Args::default(),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_windows:query_task_status`
fn query_task_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_windows:_exec_schtasks",
                Args::new([list(vec![
                    text("/Query"),
                    text("/TN"),
                    call(
                        world,
                        "hermes_cli.gateway_windows:get_task_name",
                        Args::default(),
                    )
                    .await?,
                    text("/V"),
                    text("/FO"),
                    text("LIST"),
                ])]),
            )
            .await?,
        )
        .await?;
        let code_ = part_1;
        let out = part_2;
        let _err = part_3;
        if !equal(world, &code_, &Val::Int(0)).await? {
            return Ok(NewDict::default().done());
        }
        let info = NewDict::default().done();
        let mut each_4 = Each::of(
            world,
            &world.call(&out, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let raw = thing_5;
            let line = world.call(&raw, "strip", Args::default()).await?;
            if !world.is_true(&line).await? || (!contains(world, &line, &text(":")).await?) {
                continue;
            }
            let [part_6, part_7, part_8] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            let mut key = part_6;
            let _unused = part_7;
            let mut value = part_8;
            key = world
                .call(
                    &world.call(&key, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            value = world.call(&value, "strip", Args::default()).await?;
            if equal(world, &key, &text("last result")).await? {
                world
                    .call(
                        &info,
                        "setdefault",
                        Args::new([text("last run result"), value.clone()]),
                    )
                    .await?;
            } else if contains(
                world,
                &set(
                    world,
                    vec![
                        text("status"),
                        text("last run time"),
                        text("last run result"),
                    ],
                )
                .await?,
                &key,
            )
            .await?
            {
                put_item(world, &info, &key, value.clone()).await?;
            }
        }
        Ok(info.clone())
    })
}

/// `hermes_cli.gateway_windows:_gateway_pids`
fn gateway_pids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let find_gateway_pids = world
            .look_up("hermes_cli.gateway:find_gateway_pids")
            .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(&find_gateway_pids, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_probe`
fn probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let index = locals.take("index");
        let ok_ = locals.take("ok");
        let message = locals.take("message");
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  [");
                shown_1 += &shown(world, &index, ' ', "").await?;
                shown_1.push_str("] ");
                shown_1 += &shown(
                    world,
                    &if world.is_true(&ok_).await? {
                        text("PASS")
                    } else {
                        text("FAIL")
                    },
                    ' ',
                    "4s",
                )
                .await?;
                shown_1.push_str("  ");
                shown_1 += &shown(world, &message, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_probe_missing`
fn probe_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let index = locals.take("index");
        let path = locals.take("path");
        let label = locals.take("label");
        if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway_windows:_probe",
            Args::new([index.clone(), Val::Bool(false), {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &label, ' ', "").await?;
                shown_1.push_str(" missing: ");
                shown_1 += &shown(world, &path, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_windows:_probe_pid_file`
fn probe_pid_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid_path = locals.take("pid_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_probe_missing",
                    Args::new([Val::Int(1), pid_path.clone(), text("PID file")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &pid_path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            let pid_value = if !world
                .call(&data, "get", Args::new([text("pid")]))
                .await?
                .is_none()
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([world.call(&data, "get", Args::new([text("pid")])).await?]),
                )
                .await?
            } else {
                Val::None
            };
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([Val::Int(1), Val::Bool(true), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("PID file present: ");
                    shown_2 += &shown(world, &pid_path, ' ', "").await?;
                    shown_2.push_str(" (pid=");
                    shown_2 += &shown(world, &pid_value, ' ', "").await?;
                    shown_2.push_str(")");
                    Val::from(shown_2)
                }]),
            )
            .await?;
            return Ok(Flow::Return(pid_value.clone()));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(1), Val::Bool(false), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("PID file present but unreadable: ");
                            shown_4 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.gateway_windows:_probe_lock_file`
fn probe_lock_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_probe_missing",
                    Args::new([Val::Int(2), lock_path.clone(), text("Lock file")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let is_gateway_runtime_lock_active = world
                .look_up("gateway.status:is_gateway_runtime_lock_active")
                .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([
                    Val::Int(2),
                    world
                        .call(
                            &is_gateway_runtime_lock_active,
                            "__call__",
                            Args::new([lock_path.clone()]),
                        )
                        .await?,
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("Lock file held by a live process: ");
                        shown_2 += &shown(world, &lock_path, ' ', "").await?;
                        Val::from(shown_2)
                    },
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(2), Val::Bool(false), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("Could not probe lock: ");
                            shown_4 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_probe_running_pid`
fn probe_running_pid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            let running_pid = world
                .call(
                    &get_running_pid,
                    "__call__",
                    Args::default().with("cleanup_stale", Val::Bool(false)),
                )
                .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([Val::Int(3), Val::Bool(!running_pid.is_none()), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("get_running_pid() => ");
                    shown_2 += &shown(world, &running_pid, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
            return Ok(Flow::Return(running_pid.clone()));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(3), Val::Bool(false), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("get_running_pid() raised: ");
                            shown_4 += &shown(world, &exc, 'r', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.gateway_windows:_probe_pid_exists`
fn probe_pid_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate_pid = locals.take("candidate_pid");
        if candidate_pid.is_none() {
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([
                    Val::Int(4),
                    Val::Bool(false),
                    text("No candidate PID to verify"),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
            let alive = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&pid_exists, "__call__", Args::new([candidate_pid.clone()]))
                    .await?]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([Val::Int(4), alive.clone(), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("_pid_exists(");
                    shown_2 += &shown(world, &candidate_pid, ' ', "").await?;
                    shown_2.push_str(") => ");
                    shown_2 += &shown(world, &alive, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(4), Val::Bool(false), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("_pid_exists raised: ");
                            shown_4 += &shown(world, &exc, 'r', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_probe_state_file`
fn probe_state_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state_path = locals.take("state_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_probe_missing",
                    Args::new([Val::Int(5), state_path.clone(), text("gateway_state.json")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let state_data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &state_path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            let gateway_state = world
                .call(&state_data, "get", Args::new([text("gateway_state")]))
                .await?;
            let updated_at = world
                .call(&state_data, "get", Args::new([text("updated_at")]))
                .await?;
            let mut age_str = text("");
            if world.is_true(&updated_at).await? {
                let mut done_2 = block(async {
                    let updated_dt = world
                        .call(
                            &world.look_up("hermes_cli.gateway_windows:datetime").await?,
                            "fromisoformat",
                            Args::new([updated_at.clone()]),
                        )
                        .await?;
                    let age_seconds = call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &op(
                                    world,
                                    Op::Sub,
                                    &world
                                        .call(
                                            &world
                                                .look_up("hermes_cli.gateway_windows:datetime")
                                                .await?,
                                            "now",
                                            Args::new([world
                                                .look_up("hermes_cli.gateway_windows:UTC")
                                                .await?]),
                                        )
                                        .await?,
                                    &updated_dt,
                                )
                                .await?,
                                "total_seconds",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                    age_str = {
                        let mut shown_3 = String::new();
                        shown_3.push_str(" (updated ");
                        shown_3 += &shown(world, &age_seconds, ' ', "").await?;
                        shown_3.push_str("s ago)");
                        Val::from(shown_3)
                    };
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_2 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                        done_2 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            call(
                world,
                "hermes_cli.gateway_windows:_probe",
                Args::new([
                    Val::Int(5),
                    Val::Bool(
                        contains(
                            world,
                            &Val::tuple([text("running"), text("degraded")]),
                            &gateway_state,
                        )
                        .await?,
                    ),
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("gateway_state.json state=");
                        shown_5 += &shown(world, &gateway_state, 'r', "").await?;
                        shown_5 += &shown(world, &age_str, ' ', "").await?;
                        Val::from(shown_5)
                    },
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(5), Val::Bool(false), {
                            let mut shown_7 = String::new();
                            shown_7.push_str("gateway_state.json present but unreadable: ");
                            shown_7 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_probe_exit_diag`
fn probe_exit_diag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diag_path = locals.take("diag_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_probe_missing",
                    Args::new([Val::Int(6), diag_path.clone(), text("exit-diag log")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let mut tail = Val::None;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([diag_path.clone(), text("rb")]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                world
                    .call(&fh, "seek", Args::new([Val::Int(0), Val::Int(2)]))
                    .await?;
                let size = world.call(&fh, "tell", Args::default()).await?;
                world
                    .call(
                        &fh,
                        "seek",
                        Args::new([call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                op(world, Op::Sub, &size, &Val::Int(4096)).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                tail = world
                    .call(
                        &world
                            .call(
                                &world.call(&fh, "read", Args::default()).await?,
                                "decode",
                                Args::new([text("utf-8")]).with("errors", text("replace")),
                            )
                            .await?,
                        "splitlines",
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
            let last_event = {
                let mut found_5 = None;
                let mut each_7 = Each::of(
                    world,
                    &call(world, "builtins:reversed", Args::new([tail.clone()])).await?,
                )
                .await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let ln = thing_8;
                    if !(world
                        .is_true(&world.call(&ln, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    found_5 = Some(ln.clone());
                    break 'search_6;
                }
                match found_5 {
                    Some(found_5) => found_5,
                    None => text(""),
                }
            };
            if !world.is_true(&last_event).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:_probe",
                    Args::new([Val::Int(6), Val::Bool(false), {
                        let mut shown_9 = String::new();
                        shown_9.push_str("exit-diag log empty: ");
                        shown_9 += &shown(world, &diag_path, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut done_10 = block(async {
                let event = call(world, "json:loads", Args::new([last_event.clone()])).await?;
                let tag = world
                    .call(&event, "get", Args::new([text("tag"), text("?")]))
                    .await?;
                call(
                    world,
                    "hermes_cli.gateway_windows:_probe",
                    Args::new([
                        Val::Int(6),
                        Val::Bool(
                            contains(world, &Val::tuple([text("gateway.start")]), &tag).await?,
                        ),
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("Last lifecycle event: tag=");
                            shown_11 += &shown(world, &tag, ' ', "").await?;
                            shown_11.push_str(" pid=");
                            shown_11 += &shown(
                                world,
                                &world
                                    .call(&event, "get", Args::new([text("pid"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_11.push_str(" ts=");
                            shown_11 += &shown(
                                world,
                                &world
                                    .call(&event, "get", Args::new([text("ts"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_11)
                        },
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_10 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                    done_10 = block(async {
                        call(
                            world,
                            "hermes_cli.gateway_windows:_probe",
                            Args::new([Val::Int(6), Val::Bool(false), {
                                let mut shown_13 = String::new();
                                shown_13.push_str("Last lifecycle line not JSON: ");
                                shown_13 += &shown(
                                    world,
                                    &item(
                                        world,
                                        &last_event,
                                        &slice(world, Val::None, Val::Int(120), Val::None).await?,
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_13)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_14.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway_windows:_probe",
                        Args::new([Val::Int(6), Val::Bool(false), {
                            let mut shown_15 = String::new();
                            shown_15.push_str("exit-diag log unreadable: ");
                            shown_15 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_15)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_print_deep_probes`
fn print_deep_probes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = call(
            world,
            "hermes_cli.gateway_windows:_hermes_home",
            Args::default(),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("\nDeep probes:")])).await?;
        let pid_value = call(
            world,
            "hermes_cli.gateway_windows:_probe_pid_file",
            Args::new([op(world, Op::Div, &home, &text("gateway.pid")).await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_probe_lock_file",
            Args::new([op(world, Op::Div, &home, &text("gateway.lock")).await?]),
        )
        .await?;
        let running_pid = call(
            world,
            "hermes_cli.gateway_windows:_probe_running_pid",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_probe_pid_exists",
            Args::new([if !running_pid.is_none() {
                running_pid.clone()
            } else {
                pid_value.clone()
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_probe_state_file",
            Args::new([op(world, Op::Div, &home, &text("gateway_state.json")).await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_probe_exit_diag",
            Args::new([op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("logs")).await?,
                &text("gateway-exit-diag.log"),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:status`
fn status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deep = locals.take("deep");
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_print_start_attestation_warning",
            Args::default(),
        )
        .await?;
        let task_name = call(
            world,
            "hermes_cli.gateway_windows:get_task_name",
            Args::default(),
        )
        .await?;
        let task_installed = call(
            world,
            "hermes_cli.gateway_windows:is_task_registered",
            Args::default(),
        )
        .await?;
        let startup_installed = call(
            world,
            "hermes_cli.gateway_windows:is_startup_entry_installed",
            Args::default(),
        )
        .await?;
        let pids = call(
            world,
            "hermes_cli.gateway_windows:_gateway_pids",
            Args::default(),
        )
        .await?;
        let problem =
            if world.is_true(&task_installed).await? || world.is_true(&startup_installed).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:autostart_problem",
                    Args::default(),
                )
                .await?
            } else {
                Val::None
            };
        let mark = if world.is_true(&problem).await? {
            text("⚠")
        } else {
            text("✓")
        };
        if world.is_true(&task_installed).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &mark, ' ', "").await?;
                    shown_1.push_str(" Scheduled Task registered: ");
                    shown_1 += &shown(world, &task_name, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            let info = call(
                world,
                "hermes_cli.gateway_windows:query_task_status",
                Args::default(),
            )
            .await?;
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    text("status"),
                    text("last run time"),
                    text("last run result"),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if contains(world, &info, &key).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ");
                            shown_4 += &shown(
                                world,
                                &world.call(&key, "title", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(": ");
                            shown_4 +=
                                &shown(world, &item(world, &info, &key).await?, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                }
            }
            call(
                world,
                "hermes_cli.gateway_windows:_print_scheduled_task_drift",
                Args::new([task_name.clone()]),
            )
            .await?;
        } else if world.is_true(&startup_installed).await? {
            let entry = call(
                world,
                "hermes_cli.gateway_windows:get_startup_entry_path",
                Args::default(),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &mark, ' ', "").await?;
                    shown_5.push_str(" Windows login item installed: ");
                    shown_5 += &shown(
                        world,
                        &if world
                            .is_true(&world.call(&entry, "exists", Args::default()).await?)
                            .await?
                        {
                            entry.clone()
                        } else {
                            call(
                                world,
                                "hermes_cli.gateway_windows:_legacy_startup_entry_path",
                                Args::default(),
                            )
                            .await?
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text("✗ Gateway service not installed")]),
            )
            .await?;
        }
        if world.is_true(&problem).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("✗ Auto-start at sign-in cannot start the gateway: ");
                    shown_6 += &shown(world, &problem, ' ', "").await?;
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        let warn_legacy_launchers = world
            .look_up("hermes_cli.gateway_windows_legacy:warn_legacy_launchers")
            .await?;
        world
            .call(&warn_legacy_launchers, "__call__", Args::default())
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([if world.is_true(&pids).await? {
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("✓ Gateway process running (PID: ");
                    shown_7 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([call(
                                    world,
                                    "builtins:map",
                                    Args::new([world.name("builtins:str")?, pids.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str(")");
                    Val::from(shown_7)
                }
            } else {
                text("✗ No gateway process detected")
            }]),
        )
        .await?;
        if world.is_true(&deep).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("  Task name:        ");
                    shown_8 += &shown(world, &task_name, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("  Task script:      ");
                    shown_9 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_windows:get_task_script_path",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("  Startup entry:    ");
                    shown_10 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_windows:get_startup_entry_path",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_print_deep_probes",
                Args::default(),
            )
            .await?;
        }
        if !world.is_true(&task_installed).await?
            && !world.is_true(&startup_installed).await?
            && !world.is_true(&pids).await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("\nTo install:\n  hermes gateway install")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:start`
fn start(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_print_start_attestation_warning",
            Args::default(),
        )
        .await?;
        let running_pids = call(
            world,
            "hermes_cli.gateway_windows:_gateway_pids",
            Args::default(),
        )
        .await?;
        let retire_sessions_only_owner = world
            .look_up("hermes_cli.gateway_runtime_replace:retire_sessions_only_owner")
            .await?;
        if world.is_true(&running_pids).await?
            && !(world
                .is_true(
                    &world
                        .call(&retire_sessions_only_owner, "__call__", Args::default())
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "hermes_cli.gateway_windows:_report_already_running",
                Args::new([running_pids.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:is_startup_entry_installed",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            let mut start_on_login = call(
                world,
                "hermes_cli.gateway_windows:_install_choice_from_env",
                Args::new([text("HERMES_GATEWAY_INSTALL_START_ON_LOGIN")]),
            )
            .await?;
            if start_on_login.is_none() {
                let prompt_yes_no = world.look_up("hermes_cli.setup:prompt_yes_no").await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("✗ Gateway service is not installed")]),
                )
                .await?;
                start_on_login = {
                    let first_1 = call(
                        world,
                        "hermes_cli.gateway_windows:_console_can_answer",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        world
                            .call(
                                &prompt_yes_no,
                                "__call__",
                                Args::new([
                                    text("  Install it now so the gateway starts on login?"),
                                    Val::Bool(true),
                                ]),
                            )
                            .await?
                    } else {
                        first_1
                    }
                };
            }
            if world.is_true(&start_on_login).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:install",
                    Args::default()
                        .with("force", Val::Bool(false))
                        .with("start_now", Val::Bool(true))
                        .with("start_on_login", Val::Bool(true)),
                )
                .await?;
                return Ok(Val::None);
            }
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "ℹ Login auto-start not installed; add it later with: hermes gateway install",
                )]),
            )
            .await?;
        } else if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway_windows:reconcile_scheduled_task",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:get_task_name",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway_windows:_spawn_detached",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_report_gateway_start",
            Args::new([text("direct spawn")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_drain_gateway_pid`
fn drain_gateway_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let drain_timeout = locals.take("drain_timeout");
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        let mut write_planned_stop_marker = Val::None;
        let mut wait_for_pid_exit = Val::None;
        let mut done_1 = block(async {
            write_planned_stop_marker = world
                .look_up("gateway.status:write_planned_stop_marker")
                .await?;
            wait_for_pid_exit = world
                .look_up("hermes_cli.gateway:_wait_for_pid_exit")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            world
                .call(
                    &write_planned_stop_marker,
                    "__call__",
                    Args::new([pid.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &wait_for_pid_exit,
                "__call__",
                Args::new([
                    pid.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([drain_timeout.clone(), Val::Float(1.0)]),
                    )
                    .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.gateway_windows:_windows_stop_drain_timeout`
fn windows_stop_drain_timeout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut configured = Val::None;
        let mut done_1 = block(async {
            let get_restart_drain_timeout = world
                .look_up("hermes_cli.gateway:_get_restart_drain_timeout")
                .await?;
            configured = call(
                world,
                "builtins:float",
                Args::new([{
                    let first_2 = world
                        .call(&get_restart_drain_timeout, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Float(30.0)
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    configured = Val::Float(30.0);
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
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(1.0),
                call(
                    world,
                    "builtins:min",
                    Args::new([configured.clone(), Val::Float(30.0)]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_gateway_pid_identities`
fn gateway_pid_identities(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let mut get_process_start_time = Val::None;
        let mut done_1 = block(async {
            get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let new_3 = NewDict::default();
                        let mut each_4 = Each::of(world, &pids).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let pid = thing_5;
                            new_3.put(pid.clone(), Val::None);
                        }
                        new_3.done()
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(world, &pids).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let pid = thing_8;
                new_6.put(
                    pid.clone(),
                    world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                );
            }
            new_6.done()
        })
    })
}

/// `hermes_cli.gateway_windows:_force_terminate_known_gateway_pids`
fn force_terminate_known_gateway_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identities = locals.take("identities");
        let mut pid_exists = Val::None;
        let mut terminate_pid = Val::None;
        let mut done_1 = block(async {
            pid_exists = world.look_up("gateway.status:_pid_exists").await?;
            terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let own_pid = call(world, "os:getpid", Args::default()).await?;
        let mut killed = Val::Int(0);
        let mut exc = Val::None;
        let mut each_3 = Each::of(
            world,
            &world.call(&identities, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let pid = part_5;
            let expected_start_time = part_6;
            if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || (equal(world, &pid, &own_pid).await?)
            {
                continue;
            }
            let mut done_7 = block(async {
                if !(world
                    .is_true(
                        &world
                            .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                world
                    .call(
                        &terminate_pid,
                        "__call__",
                        Args::new([pid.clone()])
                            .with("force", Val::Bool(true))
                            .with("expected_start_time", expected_start_time.clone()),
                    )
                    .await?;
                killed = change(world, Op::Add, &killed, &Val::Int(1)).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:ProcessLookupError")?).await? {
                    done_7 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_8, &world.name("builtins:PermissionError")?).await? {
                    done_7 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("⚠ Permission denied to kill PID ");
                                shown_9 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("Failed to kill PID ");
                                shown_10 += &shown(world, &pid, ' ', "").await?;
                                shown_10.push_str(": ");
                                shown_10 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_10)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(killed.clone())
    })
}

/// `hermes_cli.gateway_windows:_collect_gateway_stop_pids`
fn collect_gateway_stop_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let primary_pid = locals.take("primary_pid");
        let pids = list(vec![]);
        if !primary_pid.is_none()
            && (ordered(world, &primary_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            world
                .call(&pids, "append", Args::new([primary_pid.clone()]))
                .await?;
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_gateway_pids",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pid = thing_3;
                if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                    && (!contains(world, &pids, &pid).await?)
                {
                    world
                        .call(&pids, "append", Args::new([pid.clone()]))
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(pids.clone())
    })
}

/// `hermes_cli.gateway_windows:stop`
fn stop(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
        call(
            world,
            "hermes_cli.gateway_windows:_clear_start_attestation",
            Args::default(),
        )
        .await?;
        let cancel_login_item_relaunches = world
            .look_up("hermes_cli.gateway_windows_startup:cancel_login_item_relaunches")
            .await?;
        world
            .call(&cancel_login_item_relaunches, "__call__", Args::default())
            .await?;
        let pid = world
            .call(&get_running_pid, "__call__", Args::default())
            .await?;
        let stop_pids = call(
            world,
            "hermes_cli.gateway_windows:_collect_gateway_stop_pids",
            Args::new([pid.clone()]),
        )
        .await?;
        let identities = call(
            world,
            "hermes_cli.gateway_windows:_gateway_pid_identities",
            Args::new([stop_pids.clone()]),
        )
        .await?;
        let drained = {
            let first_1 = Val::Bool(!pid.is_none());
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.gateway_windows:_drain_gateway_pid",
                    Args::new([
                        pid.clone(),
                        call(
                            world,
                            "hermes_cli.gateway_windows:_windows_stop_drain_timeout",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                first_1
            }
        };
        let mut stopped_any = drained.clone();
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:is_task_registered",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_exec_schtasks",
                    Args::new([list(vec![
                        text("/End"),
                        text("/TN"),
                        call(
                            world,
                            "hermes_cli.gateway_windows:get_task_name",
                            Args::default(),
                        )
                        .await?,
                    ])]),
                )
                .await?,
            )
            .await?;
            let code_ = part_2;
            let _out = part_3;
            let err = part_4;
            if equal(world, &code_, &Val::Int(0)).await? {
                stopped_any = Val::Bool(true);
            } else if !contains(
                world,
                &world
                    .call(
                        &{
                            let first_6 = err.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        },
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("not running"),
            )
            .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("⚠ schtasks /End returned code ");
                        shown_5 += &shown(world, &code_, ' ', "").await?;
                        shown_5.push_str(": ");
                        shown_5 += &shown(
                            world,
                            &world.call(&err, "strip", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            }
        }
        let late_pids = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_windows:_collect_gateway_stop_pids",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let pid_2 = thing_9;
                if !(!contains(world, &identities, &pid_2).await?) {
                    continue;
                }
                all_7.push(pid_2.clone());
            }
            all_7
        });
        world
            .call(
                &identities,
                "update",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:_gateway_pid_identities",
                    Args::new([late_pids.clone()]),
                )
                .await?]),
            )
            .await?;
        let killed = call(
            world,
            "hermes_cli.gateway_windows:_force_terminate_known_gateway_pids",
            Args::new([identities.clone()]),
        )
        .await?;
        if world.is_true(&killed).await? {
            stopped_any = Val::Bool(true);
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("✓ Killed ");
                    shown_10 += &shown(world, &killed, ' ', "").await?;
                    shown_10.push_str(" gateway process(es)");
                    Val::from(shown_10)
                }]),
            )
            .await?;
        }
        if world.is_true(&stopped_any).await? {
            call(
                world,
                "builtins:print",
                Args::new([if world.is_true(&drained).await? {
                    text("✓ Gateway stopped (drained cleanly)")
                } else {
                    text("✓ Gateway stopped")
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text("✗ No gateway was running")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:_wait_for_gateway_absent`
fn wait_for_gateway_absent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_s = locals.take("timeout_s");
        let interval_s = locals.take("interval_s");
        let get_running_pid = Shared::of(world.look_up("gateway.status:get_running_pid").await?);
        let absent = world.closure(
            "hermes_cli.gateway_windows:_wait_for_gateway_absent.<locals>._absent",
            &[],
            wait_for_gateway_absent_absent,
            vec![],
            &[("get_running_pid", &get_running_pid)],
        );
        call(
            world,
            "hermes_cli.gateway_windows:poll_until",
            Args::new([
                absent.clone(),
                call(
                    world,
                    "builtins:max",
                    Args::new([timeout_s.clone(), interval_s.clone()]),
                )
                .await?,
                interval_s.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_windows:_wait_for_gateway_absent.<locals>._absent`
fn wait_for_gateway_absent_absent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_running_pid = locals.shared("get_running_pid");
        Ok(Val::Bool(
            (world
                .call(&get_running_pid.get(), "__call__", Args::default())
                .await?
                .is_none())
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_windows:_gateway_pids",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?),
        ))
    })
}

/// `hermes_cli.gateway_windows:_mark_planned_restart`
fn mark_planned_restart(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let write_planned_restart_marker = world
            .look_up("gateway.restart_notice:write_planned_restart_marker")
            .await?;
        world
            .call(&write_planned_restart_marker, "__call__", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_windows:restart`
fn restart(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_windows:_assert_windows",
            Args::default(),
        )
        .await?;
        call(world, "hermes_cli.gateway_windows:stop", Args::default()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_wait_for_gateway_absent",
                    Args::default().with("timeout_s", Val::Float(30.0)),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "⚠ Gateway still present after stop; forcing termination before restart...",
                )]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_windows:_force_terminate_known_gateway_pids",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_windows:_gateway_pid_identities",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_windows:_collect_gateway_stop_pids",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_windows:_wait_for_gateway_absent",
                        Args::default().with("timeout_s", Val::Float(10.0)),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("Gateway process still detected after force kill; refusing to start a duplicate. Investigate stray PIDs before retrying.")])).await?).await);
            }
        }
        let wait_for_api_server_port_free = world
            .look_up("hermes_cli.gateway:_wait_for_api_server_port_free")
            .await?;
        world
            .call(&wait_for_api_server_port_free, "__call__", Args::default())
            .await?;
        call(
            world,
            "hermes_cli.gateway_windows:_mark_planned_restart",
            Args::default(),
        )
        .await?;
        call(world, "hermes_cli.gateway_windows:start", Args::default()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_windows:_wait_for_gateway_ready",
                    Args::default().with("timeout_s", Val::Float(15.0)),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("Gateway restart did not produce a running gateway process. Check logs/gateway.log and run `hermes gateway status`.")])).await?).await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_windows:_launcher_owned_exit_line",
        launcher_owned_exit_line
    ),
    code!(
        "hermes_cli.gateway_windows:_schtasks_encoding",
        schtasks_encoding
    ),
    code!(
        "hermes_cli.gateway_windows:_windows_console_encodings",
        windows_console_encodings
    ),
    code!(
        "hermes_cli.gateway_windows:_decode_schtasks_output",
        decode_schtasks_output
    ),
    code!("hermes_cli.gateway_windows:_assert_windows", assert_windows),
    code!("hermes_cli.gateway_windows:_hermes_home", hermes_home),
    code!(
        "hermes_cli.gateway_windows:hermes_service_roots",
        hermes_service_roots
    ),
    code!(
        "hermes_cli.gateway_windows:_normalize_windows_path",
        normalize_windows_path
    ),
    code!(
        "hermes_cli.gateway_windows:hermes_owns_windows_service",
        hermes_owns_windows_service
    ),
    code!(
        "hermes_cli.gateway_windows:_preserve_hermes_home_path",
        preserve_hermes_home_path
    ),
    code!(
        "hermes_cli.gateway_windows:_quote_cmd_script_arg",
        quote_cmd_script_arg
    ),
    code!(
        "hermes_cli.gateway_windows:_quote_vbs_string",
        quote_vbs_string
    ),
    code!("hermes_cli.gateway_windows:_exec_schtasks", exec_schtasks),
    code!(
        "hermes_cli.gateway_windows:_should_fall_back",
        should_fall_back
    ),
    code!(
        "hermes_cli.gateway_windows:_is_access_denied",
        is_access_denied
    ),
    code!(
        "hermes_cli.gateway_windows:_is_running_as_admin",
        is_running_as_admin
    ),
    code!(
        "hermes_cli.gateway_windows:_current_profile_cli_args",
        current_profile_cli_args
    ),
    code!(
        "hermes_cli.gateway_windows:_launch_elevated_gateway_command",
        launch_elevated_gateway_command
    ),
    code!(
        "hermes_cli.gateway_windows:_launch_elevated_install",
        launch_elevated_install
    ),
    code!("hermes_cli.gateway_windows:get_task_name", get_task_name),
    code!(
        "hermes_cli.gateway_windows:_sanitize_filename",
        sanitize_filename
    ),
    code!(
        "hermes_cli.gateway_windows:get_task_script_path",
        get_task_script_path
    ),
    code!("hermes_cli.gateway_windows:_startup_dir", startup_dir),
    code!(
        "hermes_cli.gateway_windows:get_startup_entry_path",
        get_startup_entry_path
    ),
    code!(
        "hermes_cli.gateway_windows:_legacy_startup_entry_path",
        legacy_startup_entry_path
    ),
    code!(
        "hermes_cli.gateway_windows:_startup_staging_path",
        startup_staging_path
    ),
    code!(
        "hermes_cli.gateway_windows:_stable_gateway_working_dir",
        stable_gateway_working_dir
    ),
    code!(
        "hermes_cli.gateway_windows:_gateway_run_argv",
        gateway_run_argv
    ),
    code!(
        "hermes_cli.gateway_windows:_launcher_settings",
        launcher_settings
    ),
    code!(
        "hermes_cli.gateway_windows:_launcher_pythonpath_entries",
        launcher_pythonpath_entries
    ),
    code!(
        "hermes_cli.gateway_windows:_build_gateway_cmd_script",
        build_gateway_cmd_script
    ),
    code!(
        "hermes_cli.gateway_windows:_build_gateway_vbs_script",
        build_gateway_vbs_script
    ),
    code!(
        "hermes_cli.gateway_windows:_build_startup_launcher",
        build_startup_launcher
    ),
    code!(
        "hermes_cli.gateway_windows:_launcher_scripts",
        launcher_scripts
    ),
    code!(
        "hermes_cli.gateway_windows:_render_launchers",
        render_launchers
    ),
    code!(
        "hermes_cli.gateway_windows:_write_launcher_scripts",
        write_launcher_scripts
    ),
    code!(
        "hermes_cli.gateway_windows:_write_task_script",
        write_task_script
    ),
    code!(
        "hermes_cli.gateway_windows:launcher_script_drift",
        launcher_script_drift
    ),
    code!("hermes_cli.gateway_windows:_atomic_write", atomic_write),
    code!(
        "hermes_cli.gateway_windows:_resolve_task_user",
        resolve_task_user
    ),
    code!(
        "hermes_cli.gateway_windows:_build_scheduled_task_xml",
        build_scheduled_task_xml
    ),
    code!(
        "hermes_cli.gateway_windows:_install_scheduled_task",
        install_scheduled_task
    ),
    code!(
        "hermes_cli.gateway_windows:_install_startup_entry",
        install_startup_entry
    ),
    code!(
        "hermes_cli.gateway_windows:_remove_startup_entries",
        remove_startup_entries
    ),
    code!(
        "hermes_cli.gateway_windows:redundant_autostart_entries",
        redundant_autostart_entries
    ),
    code!(
        "hermes_cli.gateway_windows:reconcile_autostart_launchers",
        reconcile_autostart_launchers
    ),
    code!(
        "hermes_cli.gateway_windows:_resolve_detached_python",
        resolve_detached_python
    ),
    code!(
        "hermes_cli.gateway_windows:_prepend_pythonpath",
        prepend_pythonpath
    ),
    code!(
        "hermes_cli.gateway_windows:_build_gateway_argv",
        build_gateway_argv
    ),
    code!(
        "hermes_cli.gateway_windows:windowless_gateway_restart_spec",
        windowless_gateway_restart_spec
    ),
    code!("hermes_cli.gateway_windows:_spawn_detached", spawn_detached),
    code!(
        "hermes_cli.gateway_windows:_stdin_is_interactive",
        stdin_is_interactive
    ),
    code!("hermes_cli.gateway_windows:_stdout_isatty", stdout_isatty),
    code!(
        "hermes_cli.gateway_windows:_stdin_console_mode_ok",
        stdin_console_mode_ok
    ),
    code!(
        "hermes_cli.gateway_windows:_console_can_answer",
        console_can_answer
    ),
    code!(
        "hermes_cli.gateway_windows:_install_choice_from_env",
        install_choice_from_env
    ),
    code!(
        "hermes_cli.gateway_windows:_prompt_install_choices",
        prompt_install_choices
    ),
    code!(
        "hermes_cli.gateway_windows:_report_already_running",
        report_already_running
    ),
    code!(
        "hermes_cli.gateway_windows:_start_or_report_running",
        start_or_report_running
    ),
    code!(
        "hermes_cli.gateway_windows:_install_startup_fallback",
        install_startup_fallback
    ),
    code!(
        "hermes_cli.gateway_windows:_offer_elevated_install",
        offer_elevated_install
    ),
    code!("hermes_cli.gateway_windows:install", install),
    code!(
        "hermes_cli.gateway_windows:_live_gateway_pids",
        live_gateway_pids
    ),
    code!(
        "hermes_cli.gateway_windows:_confirm_gateway_stable",
        confirm_gateway_stable
    ),
    code!(
        "hermes_cli.gateway_windows:_wait_for_gateway_ready",
        wait_for_gateway_ready
    ),
    code!(
        "hermes_cli.gateway_windows:_start_attestation_path",
        start_attestation_path
    ),
    code!(
        "hermes_cli.gateway_windows:_write_start_attestation",
        write_start_attestation
    ),
    code!(
        "hermes_cli.gateway_windows:_clear_start_attestation",
        clear_start_attestation
    ),
    code!(
        "hermes_cli.gateway_windows:_attestation_within_horizon",
        attestation_within_horizon
    ),
    code!(
        "hermes_cli.gateway_windows:_attestation_generation",
        attestation_generation
    ),
    code!(
        "hermes_cli.gateway_windows:_consume_start_attestation",
        consume_start_attestation
    ),
    code!(
        "hermes_cli.gateway_windows:_read_start_attestation",
        read_start_attestation
    ),
    code!(
        "hermes_cli.gateway_windows:_attested_pids_from",
        attested_pids_from
    ),
    code!(
        "hermes_cli.gateway_windows:_attested_create_time",
        attested_create_time
    ),
    code!(
        "hermes_cli.gateway_windows:_attested_pid_exited_cleanly",
        attested_pid_exited_cleanly
    ),
    code!("hermes_cli.gateway_windows:_attested_dead", attested_dead),
    code!(
        "hermes_cli.gateway_windows:attested_death_generation",
        attested_death_generation
    ),
    code!(
        "hermes_cli.gateway_windows:check_start_attestation",
        check_start_attestation
    ),
    code!(
        "hermes_cli.gateway_windows:_format_attestation_warning",
        format_attestation_warning
    ),
    code!("hermes_cli.gateway_windows:_task_run_hint", task_run_hint),
    code!(
        "hermes_cli.gateway_windows:_print_task_run_hint",
        print_task_run_hint
    ),
    code!(
        "hermes_cli.gateway_windows:_print_start_attestation_warning",
        print_start_attestation_warning
    ),
    code!(
        "hermes_cli.gateway_windows:_report_gateway_start",
        report_gateway_start
    ),
    code!(
        "hermes_cli.gateway_windows:_print_next_steps",
        print_next_steps
    ),
    code!("hermes_cli.gateway_windows:uninstall", uninstall),
    code!(
        "hermes_cli.gateway_windows:is_task_registered",
        is_task_registered
    ),
    code!(
        "hermes_cli.gateway_windows:is_startup_entry_installed",
        is_startup_entry_installed
    ),
    code!(
        "hermes_cli.gateway_windows:_query_scheduled_task_xml",
        query_scheduled_task_xml
    ),
    code!(
        "hermes_cli.gateway_windows:registered_task_launchers",
        registered_task_launchers
    ),
    code!(
        "hermes_cli.gateway_windows:_task_xml_leaf_values",
        task_xml_leaf_values
    ),
    code!(
        "hermes_cli.gateway_windows:compare_scheduled_task_drift",
        compare_scheduled_task_drift
    ),
    code!(
        "hermes_cli.gateway_windows:scheduled_task_drift",
        scheduled_task_drift
    ),
    code!(
        "hermes_cli.gateway_windows:_print_scheduled_task_drift",
        print_scheduled_task_drift
    ),
    code!(
        "hermes_cli.gateway_windows:reconcile_scheduled_task",
        reconcile_scheduled_task
    ),
    code!("hermes_cli.gateway_windows:is_installed", is_installed),
    code!(
        "hermes_cli.gateway_windows:query_task_status",
        query_task_status
    ),
    code!("hermes_cli.gateway_windows:_gateway_pids", gateway_pids),
    code!("hermes_cli.gateway_windows:_probe", probe),
    code!("hermes_cli.gateway_windows:_probe_missing", probe_missing),
    code!("hermes_cli.gateway_windows:_probe_pid_file", probe_pid_file),
    code!(
        "hermes_cli.gateway_windows:_probe_lock_file",
        probe_lock_file
    ),
    code!(
        "hermes_cli.gateway_windows:_probe_running_pid",
        probe_running_pid
    ),
    code!(
        "hermes_cli.gateway_windows:_probe_pid_exists",
        probe_pid_exists
    ),
    code!(
        "hermes_cli.gateway_windows:_probe_state_file",
        probe_state_file
    ),
    code!(
        "hermes_cli.gateway_windows:_probe_exit_diag",
        probe_exit_diag
    ),
    code!(
        "hermes_cli.gateway_windows:_print_deep_probes",
        print_deep_probes
    ),
    code!("hermes_cli.gateway_windows:status", status),
    code!("hermes_cli.gateway_windows:start", start),
    code!(
        "hermes_cli.gateway_windows:_drain_gateway_pid",
        drain_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_windows:_windows_stop_drain_timeout",
        windows_stop_drain_timeout
    ),
    code!(
        "hermes_cli.gateway_windows:_gateway_pid_identities",
        gateway_pid_identities
    ),
    code!(
        "hermes_cli.gateway_windows:_force_terminate_known_gateway_pids",
        force_terminate_known_gateway_pids
    ),
    code!(
        "hermes_cli.gateway_windows:_collect_gateway_stop_pids",
        collect_gateway_stop_pids
    ),
    code!("hermes_cli.gateway_windows:stop", stop),
    code!(
        "hermes_cli.gateway_windows:_wait_for_gateway_absent",
        wait_for_gateway_absent
    ),
    code!(
        "hermes_cli.gateway_windows:_mark_planned_restart",
        mark_planned_restart
    ),
    code!("hermes_cli.gateway_windows:restart", restart),
];
