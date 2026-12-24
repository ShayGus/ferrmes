//! `hermes_cli._early_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli._early_recovery:restore_quarantined_shims`
fn restore_quarantined_shims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let moved = locals.take("moved");
        let mut stream = locals.take("stream");
        let backoff_ms = locals.take("backoff_ms");
        if stream.is_none() {
            stream = world.look_up("sys:stderr").await?;
        }
        let failed = list(vec![]);
        let mut delay_ms = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(world, &moved).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let original = part_3;
            let quarantined = part_4;
            let mut last_exc = Val::None;
            let mut each_5 = Each::of(world, &backoff_ms).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                delay_ms = thing_6;
                let mut done_7 = block(async {
                    if world
                        .is_true(
                            &call(world, "posixpath:exists", Args::new([original.clone()])).await?,
                        )
                        .await?
                        || !(world
                            .is_true(
                                &call(world, "posixpath:exists", Args::new([quarantined.clone()]))
                                    .await?,
                            )
                            .await?)
                    {
                        last_exc = Val::None;
                        return Ok(Flow::Break);
                    }
                    if world.is_true(&delay_ms).await? {
                        call(
                            world,
                            "time:sleep",
                            Args::new([op(world, Op::Div, &delay_ms, &Val::Float(1000.0)).await?]),
                        )
                        .await?;
                    }
                    call(
                        world,
                        "os:rename",
                        Args::new([quarantined.clone(), original.clone()]),
                    )
                    .await?;
                    last_exc = Val::None;
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_8.clone());
                        done_7 = block(async {
                            last_exc = exc.clone();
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
            if last_exc.is_none() {
                continue;
            }
            world
                .call(
                    &failed,
                    "append",
                    Args::new([Val::tuple([original.clone(), quarantined.clone()])]),
                )
                .await?;
            let name = call(
                world,
                "posixpath:basename",
                Args::new([call(world, "builtins:str", Args::new([original.clone()])).await?]),
            )
            .await?;
            let stem = if world
                .is_true(
                    &world
                        .call(
                            &world.call(&name, "lower", Args::default()).await?,
                            "endswith",
                            Args::new([text(".exe")]),
                        )
                        .await?,
                )
                .await?
            {
                item(
                    world,
                    &name,
                    &slice(world, Val::None, Val::Int(-4), Val::None).await?,
                )
                .await?
            } else {
                name.clone()
            };
            call(world, "builtins:print", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("  ✖ FAILED to restore ");
shown_9 += &shown(world, &name, ' ', "").await?;
shown_9.push_str(" (");
shown_9 += &shown(world, &world.get(&last_exc, "__class__.__name__").await?, ' ', "").await?;
shown_9.push_str(") — it is still quarantined as ");
shown_9 += &shown(world, &call(world, "posixpath:basename", Args::new([call(world, "builtins:str", Args::new([quarantined.clone()])).await?])).await?, ' ', "").await?;
shown_9.push_str(".\n    `");
shown_9 += &shown(world, &stem, ' ', "").await?;
shown_9.push_str("` will NOT be on PATH until it is put back. Run this, then re-run the update:\n      move \"");
shown_9 += &shown(world, &quarantined, ' ', "").await?;
shown_9.push_str("\" \"");
shown_9 += &shown(world, &original, ' ', "").await?;
shown_9.push_str("\"");
Val::from(shown_9) }]).with("file", stream.clone())).await?;
        }
        Ok(failed.clone())
    })
}

/// `hermes_cli._early_recovery:_project_root`
fn project_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .get(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli._early_recovery:Path",
                            Args::new([world
                                .look_up("hermes_cli._early_recovery:__file__")
                                .await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                "parent.parent",
            )
            .await
    })
}

/// `hermes_cli._early_recovery:_read_marker_attempts`
fn read_marker_attempts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker_path = locals.take("marker_path");
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = world
                .call(
                    &world
                        .call(
                            &marker_path,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8-sig"))
                                .with("errors", text("replace")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        if !world.is_true(&raw).await? {
            return Ok(Val::Int(0));
        }
        let mut done_3 = block(async {
            let json = world.look_up("json").await?;
            let attempts = world
                .call(
                    &world.call(&json, "loads", Args::new([raw.clone()])).await?,
                    "get",
                    Args::new([text("attempts"), Val::Int(0)]),
                )
                .await?;
            if !is_same(
                &call(world, "builtins:type", Args::new([attempts.clone()])).await?,
                &world.name("builtins:int")?,
            ) {
                return Err(raised(
                    world,
                    &call(world, "builtins:TypeError", Args::new([attempts.clone()])).await?,
                )
                .await);
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:max",
                    Args::new([Val::Int(0), attempts.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:reversed",
                            Args::new([world.call(&raw, "splitlines", Args::default()).await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let line = thing_6;
                        let [part_7, part_8, part_9] = unpack(
                            world,
                            &world
                                .call(&line, "partition", Args::new([text("=")]))
                                .await?,
                        )
                        .await?;
                        let key = part_7;
                        let separator = part_8;
                        let value = part_9;
                        if world.is_true(&separator).await?
                            && (equal(
                                world,
                                &world.call(&key, "strip", Args::default()).await?,
                                &text("attempts"),
                            )
                            .await?)
                        {
                            let mut done_10 = block(async {
                                return Ok(Flow::Return(
                                    call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            Val::Int(0),
                                            call(world, "builtins:int", Args::new([value.clone()]))
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                ));
                            })
                            .await;
                            if let Err(error_11) = &done_10 {
                                let error_11 = error_11.clone();
                                if takes(world, &error_11, &world.name("builtins:ValueError")?)
                                    .await?
                                {
                                    done_10 = block(async {
                                        return Ok(Flow::Return(Val::Int(0)));
                                    })
                                    .await;
                                }
                            }
                            match done_10? {
                                Flow::Next => {}
                                flow @ Flow::Return(_) => return Ok(flow),
                                Flow::Break => break,
                                Flow::Continue => continue,
                            }
                        }
                    }
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_process_state`
fn process_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if equal(world, &world.look_up("sys:platform").await?, &text("linux")).await? {
            let mut stat = Val::None;
            let mut done_1 = block(async {
                let scope_2 = call(
                    world,
                    "builtins:open",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("/proc/");
                            shown_4 += &shown(world, &pid, ' ', "").await?;
                            shown_4.push_str("/stat");
                            Val::from(shown_4)
                        },
                        text("rb"),
                    ]),
                )
                .await?;
                let entered_5 = enter(world, &scope_2).await?;
                let done_3 = block(async {
                    let fh = entered_5;
                    stat = world.call(&fh, "read", Args::default()).await?;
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
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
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
            let comm_end = world
                .call(&stat, "rfind", Args::new([Val::from(vec![41])]))
                .await?;
            if ordered(world, &comm_end, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                return Ok(Val::None);
            }
            return Ok({
                let first_7 = world
                    .call(
                        &item(
                            world,
                            &stat,
                            &slice(
                                world,
                                op(world, Op::Add, &comm_end, &Val::Int(2)).await?,
                                op(world, Op::Add, &comm_end, &Val::Int(3)).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "decode",
                        Args::new([text("ascii"), text("replace")]),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::None
                }
            });
        }
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            let mut out = Val::None;
            let mut done_8 = block(async {
                out = world
                    .get(
                        &call(
                            world,
                            "subprocess:run",
                            Args::new([list(vec![
                                text("ps"),
                                text("-o"),
                                text("stat="),
                                text("-p"),
                                call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            ])])
                            .with("capture_output", Val::Bool(true))
                            .with("text", Val::Bool(true))
                            .with("encoding", text("utf-8"))
                            .with("errors", text("replace"))
                            .with("timeout", Val::Int(5))
                            .with("check", Val::Bool(false)),
                        )
                        .await?,
                        "stdout",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.look_up("subprocess:SubprocessError").await?,
                    ]),
                )
                .await?
                {
                    done_8 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok({
                let first_10 = item(
                    world,
                    &world.call(&out, "strip", Args::default()).await?,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::None
                }
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_pid_is_running`
fn pid_is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_1 = block(async {
                let ctypes = world.look_up("ctypes").await?;
                let synchronize = Val::Int(1_048_576);
                let kernel32 = world
                    .call(
                        &ctypes,
                        "WinDLL",
                        Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
                    )
                    .await?;
                let new_2 = list(vec![
                    world.get(&ctypes, "c_ulong").await?,
                    world.get(&ctypes, "c_int").await?,
                    world.get(&ctypes, "c_ulong").await?,
                ]);
                world
                    .set(
                        &world.get(&kernel32, "OpenProcess").await?,
                        "argtypes",
                        new_2,
                    )
                    .await?;
                let new_3 = world.get(&ctypes, "c_void_p").await?;
                world
                    .set(
                        &world.get(&kernel32, "OpenProcess").await?,
                        "restype",
                        new_3,
                    )
                    .await?;
                let new_4 = list(vec![
                    world.get(&ctypes, "c_void_p").await?,
                    world.get(&ctypes, "c_ulong").await?,
                ]);
                world
                    .set(
                        &world.get(&kernel32, "WaitForSingleObject").await?,
                        "argtypes",
                        new_4,
                    )
                    .await?;
                let new_5 = world.get(&ctypes, "c_ulong").await?;
                world
                    .set(
                        &world.get(&kernel32, "WaitForSingleObject").await?,
                        "restype",
                        new_5,
                    )
                    .await?;
                let new_6 = list(vec![world.get(&ctypes, "c_void_p").await?]);
                world
                    .set(
                        &world.get(&kernel32, "CloseHandle").await?,
                        "argtypes",
                        new_6,
                    )
                    .await?;
                let new_7 = world.get(&ctypes, "c_int").await?;
                world
                    .set(
                        &world.get(&kernel32, "CloseHandle").await?,
                        "restype",
                        new_7,
                    )
                    .await?;
                let handle = world
                    .call(
                        &kernel32,
                        "OpenProcess",
                        Args::new([synchronize.clone(), Val::Bool(false), pid.clone()]),
                    )
                    .await?;
                if !world.is_true(&handle).await? {
                    return Ok(Flow::Return(Val::Bool(
                        equal(
                            world,
                            &world
                                .call(&ctypes, "get_last_error", Args::default())
                                .await?,
                            &Val::Int(5),
                        )
                        .await?,
                    )));
                }
                let done_8 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        equal(
                            world,
                            &world
                                .call(
                                    &kernel32,
                                    "WaitForSingleObject",
                                    Args::new([handle.clone(), Val::Int(0)]),
                                )
                                .await?,
                            &Val::Int(258),
                        )
                        .await?,
                    )));
                })
                .await;
                let end_9 = block(async {
                    world
                        .call(&kernel32, "CloseHandle", Args::new([handle.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await?;
                match end_9 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_8? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_1 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(true)));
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
        let mut done_11 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(
                world,
                &error_12,
                &world.name("builtins:ProcessLookupError")?,
            )
            .await?
            {
                done_11 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_12, &world.name("builtins:PermissionError")?).await? {
                done_11 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(
                world,
                &error_12,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:OverflowError")?,
                ]),
            )
            .await?
            {
                done_11 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let state = call(
            world,
            "hermes_cli._early_recovery:_process_state",
            Args::new([pid.clone()]),
        )
        .await?;
        if !state.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world.call(&state, "upper", Args::default()).await?,
                            "startswith",
                            Args::new([text("Z")]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli._early_recovery:_marker_owner_is_live`
fn marker_owner_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        let mut body = Val::None;
        let mut done_1 = block(async {
            body = world
                .call(
                    &marker,
                    "read_text",
                    Args::default()
                        .with("encoding", text("utf-8-sig"))
                        .with("errors", text("replace")),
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
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_3 = Each::of(
            world,
            &world.call(&body, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let key = part_5;
            let separator = part_6;
            let value = part_7;
            if world.is_true(&separator).await?
                && (equal(
                    world,
                    &world.call(&key, "strip", Args::default()).await?,
                    &text("pid"),
                )
                .await?)
            {
                let mut done_8 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli._early_recovery:_pid_is_running",
                            Args::new([call(
                                world,
                                "builtins:int",
                                Args::new([world.call(&value, "strip", Args::default()).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    ));
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
                        done_8 = block(async {
                            return Ok(Flow::Return(Val::Bool(false)));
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
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli._early_recovery:git_operation_in_progress`
fn git_operation_in_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let git_dir = call(
            world,
            "hermes_cli._early_recovery:_git_dir",
            Args::new([root.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli._early_recovery:_GIT_OPERATION_IN_PROGRESS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let marker = thing_2;
            let state = op(world, Op::Div, &git_dir, &marker).await?;
            if !(world
                .is_true(&world.call(&state, "exists", Args::default()).await?)
                .await?)
            {
                continue;
            }
            if equal(world, &marker, &text("rebase-apply")).await? {
                return Ok(
                    if world
                        .is_true(
                            &world
                                .call(
                                    &op(world, Op::Div, &state, &text("applying")).await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                    {
                        text("am")
                    } else {
                        text("rebase")
                    },
                );
            }
            if equal(world, &marker, &text("rebase-merge")).await? {
                return Ok(text("rebase"));
            }
            return world
                .call(
                    &world
                        .call(
                            &world
                                .call(&marker, "removesuffix", Args::new([text("_HEAD")]))
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "replace",
                    Args::new([text("_"), text("-")]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_git_dir`
fn git_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let dot_git = op(world, Op::Div, &root, &text(".git")).await?;
        if world
            .is_true(&world.call(&dot_git, "is_file", Args::default()).await?)
            .await?
        {
            let text_ = world
                .call(
                    &world
                        .call(
                            &dot_git,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&text_, "startswith", Args::new([text("gitdir:")]))
                        .await?,
                )
                .await?
            {
                return op(
                    world,
                    Op::Div,
                    &root,
                    &world
                        .call(
                            &item(
                                world,
                                &text_,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([text("gitdir:")]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await;
            }
        }
        Ok(dot_git.clone())
    })
}

/// `hermes_cli._early_recovery:interrupted_pull_marker`
fn interrupted_pull_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli._early_recovery:_git_dir",
                Args::new([root.clone()]),
            )
            .await?,
            &world
                .look_up("hermes_cli._early_recovery:INTERRUPTED_PULL_MARKER")
                .await?,
        )
        .await
    })
}

/// `hermes_cli._early_recovery:recovery_closure_dir`
fn recovery_closure_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let pre = locals.take("pre");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli._early_recovery:is_object_id",
                    Args::new([pre.clone()]),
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
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("not a commit id: ");
                        shown_1 += &shown(world, &pre, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli._early_recovery:_git_dir",
                    Args::new([root.clone()]),
                )
                .await?,
                &world
                    .look_up("hermes_cli._early_recovery:RECOVERY_CLOSURE_DIR")
                    .await?,
            )
            .await?,
            &pre,
        )
        .await
    })
}

/// `hermes_cli._early_recovery:is_object_id`
fn is_object_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "re:fullmatch",
                Args::new([text("[0-9a-f]{40}|[0-9a-f]{64}"), {
                    let first_1 = value.clone();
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

/// `hermes_cli._early_recovery:blob_id`
fn blob_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let like = locals.take("like");
        let hashlib = world.look_up("hashlib").await?;
        world
            .call(
                &world
                    .call(
                        &hashlib,
                        "new",
                        Args::new([
                            if equal(
                                world,
                                &call(world, "builtins:len", Args::new([like.clone()])).await?,
                                &Val::Int(40),
                            )
                            .await?
                            {
                                text("sha1")
                            } else {
                                text("sha256")
                            },
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Mod,
                                    &Val::from(vec![98, 108, 111, 98, 32, 37, 100, 0]),
                                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                                )
                                .await?,
                                &data,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli._early_recovery:recovery_closure_verified`
fn recovery_closure_verified(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let closure = locals.take("closure");
        let pre = locals.take("pre");
        let mut done_1 = block(async {
let listed = call(world, "builtins:dict", Args::new([list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.call(&world.call(&op(world, Op::Div, &closure, &world.look_up("hermes_cli._early_recovery:RECOVERY_CLOSURE_MANIFEST").await?).await?, "read_text", Args::default().with("encoding", text("utf-8-sig"))).await?, "splitlines", Args::default()).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let line = thing_4;
all_2.push(item(world, &world.call(&line, "split", Args::new([text(" "), Val::Int(1)])).await?, &slice(world, Val::None, Val::None, Val::Int(-1)).await?).await?);
}
all_2 })])).await?;
return Ok(Flow::Return({ let first_12 = Val::Bool(equal(world, &call(world, "builtins:set", Args::new([listed.clone()])).await?, &set(world, { let mut all_13 = Vec::new();
all_13.extend(world.items(&world.look_up("hermes_cli._early_recovery:RECOVERY_CLOSURE").await?).await?);
all_13.push(world.look_up("hermes_cli._early_recovery:RECOVERY_CLOSURE_INIT").await?);
all_13 }).await?).await?);
if world.is_true(&first_12).await? { { let first_11 = Val::Bool(equal(world, &item(world, &listed, &world.look_up("hermes_cli._early_recovery:RECOVERY_CLOSURE_INIT").await?).await?, &call(world, "hermes_cli._early_recovery:blob_id", Args::new([Val::from(Vec::new()), pre.clone()])).await?).await?);
if world.is_true(&first_11).await? { Val::Bool({ let mut found_5 = true;
let mut each_7 = Each::of(world, &world.call(&listed, "items", Args::default()).await?).await?;
'search_6: while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let rel = part_9;
let oid = part_10;
if !(equal(world, &call(world, "hermes_cli._early_recovery:blob_id", Args::new([world.call(&op(world, Op::Div, &closure, &rel).await?, "read_bytes", Args::default()).await?, pre.clone()])).await?, &oid).await?) {
found_5 = false;
break 'search_6;
}
}
found_5 }) } else { first_11 } } } else { first_12 } }));
}).await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_git_executable`
fn git_executable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded_by_updater = locals.take("recorded_by_updater");
        let shutil = world.look_up("shutil").await?;
        if world.is_true(&recorded_by_updater).await?
            && world
                .is_true(
                    &call(
                        world,
                        "posixpath:isfile",
                        Args::new([recorded_by_updater.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_is_git",
                        Args::new([recorded_by_updater.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(recorded_by_updater.clone());
        }
        let found = world
            .call(&shutil, "which", Args::new([text("git")]))
            .await?;
        if world.is_true(&found).await? {
            return Ok(found.clone());
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let pm = world.look_up("pm").await?;
            let paths = world.look_up("pm.paths").await?;
            let lockfile = world.look_up("pm.lock:Lockfile").await?;
            let recorded = world
                .call(
                    &pm,
                    "installed_package",
                    Args::new([text("git")]).with("allow_outdated", Val::Bool(true)),
                )
                .await?;
            if !recorded.is_none()
                && (!world.get(&recorded, "binary").await?.is_none())
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&recorded, "binary").await?,
                                "is_file",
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
                        Args::new([world.get(&recorded, "binary").await?]),
                    )
                    .await?,
                ));
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&pm, "get_package", Args::new([text("git")]))
                        .await?,
                    world.call(&pm, "current_target", Args::default()).await?,
                ]),
            )
            .await?;
            let package = part_3;
            let target = part_4;
            let version = world
                .call(
                    &world
                        .call(
                            &lockfile,
                            "__call__",
                            Args::new([world
                                .call(&paths, "lockfile_path", Args::default())
                                .await?]),
                        )
                        .await?,
                    "version",
                    Args::new([text("git")]),
                )
                .await?;
            let staged = world
                .call(
                    &package,
                    "binary",
                    Args::new([
                        op(
                            world,
                            Op::Div,
                            &world.call(&paths, "store_root", Args::default()).await?,
                            &world
                                .call(
                                    &package,
                                    "store_entry",
                                    Args::new([version.clone(), target.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                        target.clone(),
                    ]),
                )
                .await?;
            if !staged.is_none()
                && world
                    .is_true(&world.call(&staged, "is_file", Args::default()).await?)
                    .await?
            {
                return Ok(Flow::Return(
                    call(world, "builtins:str", Args::new([staged.clone()])).await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(text("git"))
    })
}

/// `hermes_cli._early_recovery:_is_git`
fn is_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut probe = Val::None;
        let mut done_1 = block(async {
            probe = call(
                world,
                "subprocess:run",
                Args::new([list(vec![path.clone(), text("--version")])])
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(30))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with(
                        "creationflags",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("subprocess").await?,
                                text("CREATE_NO_WINDOW"),
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    )
                    .with("check", Val::Bool(false)),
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
                    world.look_up("subprocess:SubprocessError").await?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_3 = Val::Bool(
                equal(world, &world.get(&probe, "returncode").await?, &Val::Int(0)).await?,
            );
            if world.is_true(&first_3).await? {
                world
                    .call(
                        &world.get(&probe, "stdout").await?,
                        "startswith",
                        Args::new([text("git version")]),
                    )
                    .await?
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli._early_recovery:_trees_git_could_write`
fn trees_git_could_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let pre = locals.take("pre");
        let target = locals.take("target");
        let base = world
            .call(
                &world
                    .get(
                        &world
                            .call(
                                &git,
                                "__call__",
                                Args::new([text("merge-base"), pre.clone(), target.clone()]),
                            )
                            .await?,
                        "stdout",
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&base).await? || (equal(world, &base, &pre).await?) {
            return Ok(Val::tuple([
                list(vec![target.clone()]),
                call(world, "builtins:set", Args::default()).await?,
            ]));
        }
        let merged = world
            .call(
                &git,
                "__call__",
                Args::new([
                    text("merge-tree"),
                    text("--write-tree"),
                    text("-z"),
                    text("--name-only"),
                    text("--no-messages"),
                    pre.clone(),
                    target.clone(),
                ]),
            )
            .await?;
        if contains(
            world,
            &Val::tuple([Val::Int(0), Val::Int(1)]),
            &world.get(&merged, "returncode").await?,
        )
        .await?
        {
            let [part_1, part_2] = unpack_rest(
                world,
                &world
                    .call(
                        &world.get(&merged, "stdout").await?,
                        "split",
                        Args::new([text("\u{0}")]),
                    )
                    .await?,
                1,
            )
            .await?;
            let tree = part_1;
            let conflicted = part_2;
            return Ok(Val::tuple([
                list(vec![target.clone(), tree.clone()]),
                call(
                    world,
                    "builtins:set",
                    Args::new([call(
                        world,
                        "builtins:filter",
                        Args::new([Val::None, conflicted.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ]));
        }
        let changed = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &Val::tuple([pre.clone(), target.clone()])).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let side = thing_5;
                all_3.push(
                    call(
                        world,
                        "builtins:set",
                        Args::new([call(
                            world,
                            "builtins:filter",
                            Args::new([
                                Val::None,
                                world
                                    .call(
                                        &world
                                            .get(
                                                &world
                                                    .call(
                                                        &git,
                                                        "__call__",
                                                        Args::new([
                                                            text("diff"),
                                                            text("--name-only"),
                                                            text("-z"),
                                                            text("--no-renames"),
                                                            base.clone(),
                                                            side.clone(),
                                                        ]),
                                                    )
                                                    .await?,
                                                "stdout",
                                            )
                                            .await?,
                                        "split",
                                        Args::new([text("\u{0}")]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            all_3
        });
        Ok(Val::tuple([
            list(vec![target.clone()]),
            op(
                world,
                Op::And,
                &item(world, &changed, &Val::Int(0)).await?,
                &item(world, &changed, &Val::Int(1)).await?,
            )
            .await?,
        ]))
    })
}

/// `hermes_cli._early_recovery:_hash_worktree`
fn hash_worktree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let paths = locals.take("paths");
        let listed = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(!contains(world, &p, &text("\n")).await?) {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        let blobs = NewDict::default().done();
        if world.is_true(&listed).await? {
            let hashed = world
                .call(
                    &git,
                    "__call__",
                    Args::new([text("hash-object"), text("--stdin-paths")]).with(
                        "stdin",
                        op(
                            world,
                            Op::Add,
                            &world
                                .call(&text("\n"), "join", Args::new([listed.clone()]))
                                .await?,
                            &text("\n"),
                        )
                        .await?,
                    ),
                )
                .await?;
            if !equal(
                world,
                &world.get(&hashed, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "subprocess:SubprocessError",
                        Args::new([world
                            .call(
                                &world.get(&hashed, "stderr").await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &blobs,
                    "update",
                    Args::new([call(
                        world,
                        "builtins:zip",
                        Args::new([
                            listed.clone(),
                            world
                                .call(
                                    &world.get(&hashed, "stdout").await?,
                                    "split",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let mut each_4 = Each::of(
            world,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([paths.clone()])).await?,
                &call(world, "builtins:set", Args::new([listed.clone()])).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let path = thing_5;
            put_item(
                world,
                &blobs,
                &path,
                world
                    .call(
                        &world
                            .get(
                                &world
                                    .call(
                                        &git,
                                        "__call__",
                                        Args::new([text("hash-object"), text("--"), path.clone()]),
                                    )
                                    .await?,
                                "stdout",
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(blobs.clone())
    })
}

/// `hermes_cli._early_recovery:_modes_git_wrote`
fn modes_git_wrote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let root = locals.take("root");
        let entries = locals.take("entries");
        let links = locals.take("links");
        let mut wanted = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&entries, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path_2 = part_4;
                let [part_6, part_7, part_8] = unpack(world, &part_5).await?;
                let old_mode = part_6;
                let old_blob = part_7;
                let new = part_8;
                if !!old_blob.is_none() {
                    continue;
                }
                new_1.put(
                    path_2.clone(),
                    set(world, {
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &new).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let [part_12, part_13] = unpack(world, &thing_11).await?;
                            let m = part_12;
                            let b = part_13;
                            if !((equal(world, &b, &old_blob).await?)
                                && (!equal(world, &m, &old_mode).await?))
                            {
                                continue;
                            }
                            all_9.push(m.clone());
                        }
                        all_9
                    })
                    .await?,
                );
            }
            new_1.done()
        };
        wanted = {
            let new_14 = NewDict::default();
            let mut each_15 =
                Each::of(world, &world.call(&wanted, "items", Args::default()).await?).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_16).await?;
                let path_2 = part_17;
                let modes_2 = part_18;
                if !world.is_true(&modes_2).await? {
                    continue;
                }
                new_14.put(path_2.clone(), modes_2.clone());
            }
            new_14.done()
        };
        if !world.is_true(&wanted).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let symlinks = Val::Bool(
            !equal(
                world,
                &world
                    .call(
                        &world
                            .get(
                                &world
                                    .call(
                                        &git,
                                        "__call__",
                                        Args::new([
                                            text("config"),
                                            text("--type=bool"),
                                            text("core.symlinks"),
                                        ]),
                                    )
                                    .await?,
                                "stdout",
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &text("false"),
            )
            .await?,
        );
        let staged = world
            .call(
                &git,
                "__call__",
                Args::new([text("ls-files"), text("-s"), text("-z"), text("--")])
                    .all(&wanted, world)
                    .await?,
            )
            .await?;
        if !equal(
            world,
            &world.get(&staged, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "subprocess:SubprocessError",
                    Args::new([world
                        .call(
                            &world.get(&staged, "stderr").await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        let index = {
            let new_19 = NewDict::default();
            let mut each_20 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_22 = Vec::new();
                        let mut each_23 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&staged, "stdout").await?,
                                    "split",
                                    Args::new([text("\u{0}")]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_24) = each_23.next(world).await? {
                            let record = thing_24;
                            all_22.push(
                                world
                                    .call(&record, "partition", Args::new([text("\t")]))
                                    .await?,
                            );
                        }
                        all_22
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_21) = each_20.next(world).await? {
                let [part_25, part_26, part_27] = unpack(world, &thing_21).await?;
                let meta = part_25;
                let _tab = part_26;
                let path_2 = part_27;
                if !world.is_true(&path_2).await? {
                    continue;
                }
                new_19.put(
                    path_2.clone(),
                    item(
                        world,
                        &world.call(&meta, "split", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
            }
            new_19.done()
        };
        let written = call(world, "builtins:set", Args::default()).await?;
        let mut shown_ = Val::None;
        let mut each_28 =
            Each::of(world, &world.call(&wanted, "items", Args::default()).await?).await?;
        while let Some(thing_29) = each_28.next(world).await? {
            let [part_30, part_31] = unpack(world, &thing_29).await?;
            let path = part_30;
            let modes = part_31;
            if contains(world, &links, &path).await? {
                shown_ = set(world, vec![text("120000")]).await?;
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &root, &path).await?,
                            "is_file",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                shown_ = call(world, "builtins:set", Args::default()).await?;
            } else {
                shown_ =
                    if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                        call(
                            world,
                            "builtins:set",
                            Args::new([world
                                .look_up("hermes_cli._early_recovery:_REGULAR_FILE_MODES")
                                .await?]),
                        )
                        .await?
                    } else {
                        set(
                            world,
                            vec![if world
                                .is_true(
                                    &op(
                                        world,
                                        Op::And,
                                        &world
                                            .get(
                                                &world
                                                    .call(
                                                        &op(world, Op::Div, &root, &path).await?,
                                                        "stat",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                "st_mode",
                                            )
                                            .await?,
                                        &Val::Int(64),
                                    )
                                    .await?,
                                )
                                .await?
                            {
                                text("100755")
                            } else {
                                text("100644")
                            }],
                        )
                        .await?
                    };
                if !world.is_true(&symlinks).await? {
                    world
                        .call(&shown_, "add", Args::new([text("120000")]))
                        .await?;
                }
            }
            if ((!contains(
                world,
                &shown_,
                &item(world, &item(world, &entries, &path).await?, &Val::Int(0)).await?,
            )
            .await?)
                && world
                    .is_true(&op(world, Op::And, &shown_, &modes).await?)
                    .await?)
                || (contains(
                    world,
                    &modes,
                    &world.call(&index, "get", Args::new([path.clone()])).await?,
                )
                .await?)
            {
                world
                    .call(&written, "add", Args::new([path.clone()]))
                    .await?;
            }
        }
        Ok(written.clone())
    })
}

/// `hermes_cli._early_recovery:_paths_git_wrote`
fn paths_git_wrote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let root = locals.take("root");
        let pre = locals.take("pre");
        let target = locals.take("target");
        if !equal(
            world,
            &world
                .get(
                    &world
                        .call(
                            &git,
                            "__call__",
                            Args::new([text("rev-parse"), text("-q"), text("--verify"), {
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &target, ' ', "").await?;
                                shown_1.push_str("^{commit}");
                                Val::from(shown_1)
                            }]),
                        )
                        .await?,
                    "returncode",
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli._early_recovery:_trees_git_could_write",
                Args::new([git.clone(), pre.clone(), target.clone()]),
            )
            .await?,
        )
        .await?;
        let trees = part_2;
        let unknown = part_3;
        let entries = NewDict::default().done();
        let mut meta = Val::None;
        let mut path = Val::None;
        let mut old_mode = Val::None;
        let mut new_mode = Val::None;
        let mut old_blob = Val::None;
        let mut new_blob = Val::None;
        let mut status = Val::None;
        let mut entry = Val::None;
        let mut each_4 = Each::of(world, &trees).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let tree = thing_5;
            let diff = world
                .call(
                    &git,
                    "__call__",
                    Args::new([
                        text("diff"),
                        text("--raw"),
                        text("-z"),
                        text("--no-renames"),
                        text("--no-abbrev"),
                        pre.clone(),
                        tree.clone(),
                    ]),
                )
                .await?;
            if !equal(world, &world.get(&diff, "returncode").await?, &Val::Int(0)).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "subprocess:SubprocessError",
                        Args::new([world
                            .call(&world.get(&diff, "stderr").await?, "strip", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            let parts = world
                .call(
                    &world.get(&diff, "stdout").await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?;
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        item(
                            world,
                            &parts,
                            &slice(world, Val::None, Val::None, Val::Int(2)).await?,
                        )
                        .await?,
                        item(
                            world,
                            &parts,
                            &slice(world, Val::Int(1), Val::None, Val::Int(2)).await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                meta = part_8;
                path = part_9;
                let [part_10, part_11, part_12, part_13, part_14] = unpack(
                    world,
                    &world
                        .call(
                            &world.call(&meta, "lstrip", Args::new([text(":")])).await?,
                            "split",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                old_mode = part_10;
                new_mode = part_11;
                old_blob = part_12;
                new_blob = part_13;
                status = part_14;
                if !contains(
                    world,
                    &world
                        .look_up("hermes_cli._early_recovery:_WORKTREE_BLOB_MODES")
                        .await?,
                    &if equal(world, &status, &text("D")).await? {
                        old_mode.clone()
                    } else {
                        new_mode.clone()
                    },
                )
                .await?
                {
                    continue;
                }
                entry = world
                    .call(
                        &entries,
                        "setdefault",
                        Args::new([
                            path.clone(),
                            Val::tuple([
                                old_mode.clone(),
                                if equal(world, &status, &text("A")).await? {
                                    Val::None
                                } else {
                                    old_blob.clone()
                                },
                                list(vec![]),
                            ]),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &item(world, &entry, &Val::Int(2)).await?,
                        "append",
                        Args::new([Val::tuple([
                            new_mode.clone(),
                            if equal(world, &status, &text("D")).await? {
                                Val::None
                            } else {
                                new_blob.clone()
                            },
                        ])]),
                    )
                    .await?;
            }
        }
        let links = set(world, {
            let mut all_15 = Vec::new();
            let mut each_16 = Each::of(world, &entries).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let path_2 = thing_17;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "posixpath:islink",
                            Args::new([op(world, Op::Div, &root, &path_2).await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_15.push(path_2.clone());
            }
            all_15
        })
        .await?;
        let worktree_blob = call(
            world,
            "hermes_cli._early_recovery:_hash_worktree",
            Args::new([
                git.clone(),
                list({
                    let mut all_18 = Vec::new();
                    let mut each_19 = Each::of(world, &entries).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let path_2 = thing_20;
                        if !((!contains(world, &links, &path_2).await?)
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &op(world, Op::Div, &root, &path_2).await?,
                                            "is_file",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        all_18.push(path_2.clone());
                    }
                    all_18
                }),
            ]),
        )
        .await?;
        world
            .call(
                &worktree_blob,
                "update",
                Args::new([{
                    let new_21 = NewDict::default();
                    let mut each_22 = Each::of(world, &links).await?;
                    while let Some(thing_23) = each_22.next(world).await? {
                        let path_2 = thing_23;
                        new_21.put(
                            path_2.clone(),
                            call(
                                world,
                                "hermes_cli._early_recovery:blob_id",
                                Args::new([
                                    call(
                                        world,
                                        "os:fsencode",
                                        Args::new([call(
                                            world,
                                            "os:readlink",
                                            Args::new([op(world, Op::Div, &root, &path_2).await?]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                    pre.clone(),
                                ]),
                            )
                            .await?,
                        );
                    }
                    new_21.done()
                }]),
            )
            .await?;
        let retyped = call(
            world,
            "hermes_cli._early_recovery:_modes_git_wrote",
            Args::new([git.clone(), root.clone(), entries.clone(), links.clone()]),
        )
        .await?;
        let [part_24, part_25, part_26] = unpack(
            world,
            &Val::tuple([
                list(vec![]),
                list(vec![]),
                call(world, "builtins:set", Args::default()).await?,
            ]),
        )
        .await?;
        let restore = part_24;
        let added = part_25;
        let kept = part_26;
        let mut written = Val::None;
        let mut content = Val::None;
        let mut blob = Val::None;
        let mut shown_ = Val::None;
        let mut each_27 = Each::of(
            world,
            &world.call(&entries, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_28) = each_27.next(world).await? {
            let [part_29, part_30] = unpack(world, &thing_28).await?;
            path = part_29;
            let [part_31, part_32, part_33] = unpack(world, &part_30).await?;
            old_mode = part_31;
            old_blob = part_32;
            let new = part_33;
            let [part_39, part_40] = unpack(
                world,
                &Val::tuple([
                    op(world, Op::Div, &root, &path).await?,
                    set(world, {
                        let mut all_34 = Vec::new();
                        let mut each_35 = Each::of(world, &new).await?;
                        while let Some(thing_36) = each_35.next(world).await? {
                            let [part_37, part_38] = unpack(world, &thing_36).await?;
                            let _mode = part_37;
                            let blob_2 = part_38;
                            if !world.is_true(&blob_2).await? {
                                continue;
                            }
                            all_34.push(blob_2.clone());
                        }
                        all_34
                    })
                    .await?,
                ]),
            )
            .await?;
            let file = part_39;
            let blobs = part_40;
            if !contains(world, &worktree_blob, &path).await? {
                written = Val::Bool(!old_blob.is_none());
            } else if equal(world, &item(world, &worktree_blob, &path).await?, &old_blob).await? {
                written = Val::Bool(contains(world, &retyped, &path).await?);
            } else if (contains(world, &blobs, &item(world, &worktree_blob, &path).await?).await?)
                || (contains(world, &unknown, &path).await?)
            {
                written = Val::Bool(true);
            } else if contains(world, &links, &path).await? {
                written = Val::Bool(false);
            } else {
                content = world.call(&file, "read_bytes", Args::default()).await?;
                written = Val::Bool(false);
                let mut each_41 = Each::of(world, &blobs).await?;
                while let Some(thing_42) = each_41.next(world).await? {
                    blob = thing_42;
                    shown_ = world
                        .call(
                            &git,
                            "__call__",
                            Args::new([
                                text("cat-file"),
                                text("--filters"),
                                {
                                    let mut shown_43 = String::new();
                                    shown_43.push_str("--path=");
                                    shown_43 += &shown(world, &path, ' ', "").await?;
                                    Val::from(shown_43)
                                },
                                blob.clone(),
                            ])
                            .with("text", Val::Bool(false)),
                        )
                        .await?;
                    if !equal(
                        world,
                        &world.get(&shown_, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "subprocess:SubprocessError",
                                Args::new([world
                                    .call(
                                        &world
                                            .call(
                                                &world.get(&shown_, "stderr").await?,
                                                "decode",
                                                Args::default().with("errors", text("replace")),
                                            )
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    written = {
                        let first_44 = written.clone();
                        if world.is_true(&first_44).await? {
                            first_44
                        } else {
                            world
                                .call(
                                    &world.get(&shown_, "stdout").await?,
                                    "startswith",
                                    Args::new([content.clone()]),
                                )
                                .await?
                        }
                    };
                }
            }
            if world.is_true(&written).await? {
                world
                    .call(
                        &if old_blob.is_none() {
                            added.clone()
                        } else {
                            restore.clone()
                        },
                        "append",
                        Args::new([path.clone()]),
                    )
                    .await?;
                if old_blob.is_none()
                    && (!contains(
                        world,
                        &blobs,
                        &world
                            .call(&worktree_blob, "get", Args::new([path.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    world.call(&kept, "add", Args::new([path.clone()])).await?;
                }
            }
        }
        let mut new_dirs = set(world, {
            let mut all_45 = Vec::new();
            let mut each_46 = Each::of(
                world,
                &world.call(&entries, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_47) = each_46.next(world).await? {
                let [part_48, part_49] = unpack(world, &thing_47).await?;
                let path_2 = part_48;
                let [part_50, part_51, part_52] = unpack(world, &part_49).await?;
                let _m = part_50;
                let old_blob_2 = part_51;
                let _n = part_52;
                if !old_blob_2.is_none() {
                    continue;
                }
                let mut each_53 = Each::of(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "hermes_cli._early_recovery:PurePosixPath",
                                Args::new([path_2.clone()]),
                            )
                            .await?,
                            "parents",
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_54) = each_53.next(world).await? {
                    let parent = thing_54;
                    if !(world.is_true(&world.get(&parent, "parts").await?).await?) {
                        continue;
                    }
                    all_45.push(call(world, "builtins:str", Args::new([parent.clone()])).await?);
                }
            }
            all_45
        })
        .await?;
        if world.is_true(&new_dirs).await? {
            new_dirs = change(
                world,
                Op::Sub,
                &new_dirs,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world
                        .call(
                            &world
                                .get(
                                    &world
                                        .call(
                                            &git,
                                            "__call__",
                                            Args::new([
                                                text("ls-tree"),
                                                text("-r"),
                                                text("-d"),
                                                text("--name-only"),
                                                text("-z"),
                                                pre.clone(),
                                            ]),
                                        )
                                        .await?,
                                    "stdout",
                                )
                                .await?,
                            "split",
                            Args::new([text("\u{0}")]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::tuple([
            restore.clone(),
            added.clone(),
            new_dirs.clone(),
            kept.clone(),
        ]))
    })
}

/// `hermes_cli._early_recovery:_lock_fd`
fn lock_fd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let lock = locals.take("lock");
        let mut done_1 = block(async {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                let msvcrt = world.look_up("msvcrt").await?;
                call(
                    world,
                    "os:lseek",
                    Args::new([fd.clone(), Val::Int(0), world.look_up("os:SEEK_SET").await?]),
                )
                .await?;
                world
                    .call(
                        &msvcrt,
                        "locking",
                        Args::new([
                            fd.clone(),
                            if world.is_true(&lock).await? {
                                world.get(&msvcrt, "LK_NBLCK").await?
                            } else {
                                world.get(&msvcrt, "LK_UNLCK").await?
                            },
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            } else {
                let fcntl = world.look_up("fcntl").await?;
                world
                    .call(
                        &fcntl,
                        "flock",
                        Args::new([
                            fd.clone(),
                            if world.is_true(&lock).await? {
                                op(
                                    world,
                                    Op::Or,
                                    &world.get(&fcntl, "LOCK_EX").await?,
                                    &world.get(&fcntl, "LOCK_NB").await?,
                                )
                                .await?
                            } else {
                                world.get(&fcntl, "LOCK_UN").await?
                            },
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        !(world.is_true(&lock).await?
                            && (contains(
                                world,
                                &world
                                    .look_up("hermes_cli._early_recovery:_CLAIM_HELD_ERRNOS")
                                    .await?,
                                &world.get(&exc, "errno").await?,
                            )
                            .await?)),
                    )));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli._early_recovery:_restore_claim`
fn restore_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git_dir = locals.take("git_dir");
        let mut fd = Val::None;
        let mut done_1 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    op(
                        world,
                        Op::Div,
                        &git_dir,
                        &world
                            .look_up("hermes_cli._early_recovery:_RESTORE_CLAIM")
                            .await?,
                    )
                    .await?,
                    op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_RDWR").await?,
                        &world.look_up("os:O_CREAT").await?,
                    )
                    .await?,
                    Val::Int(420),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    locals.give(Val::Bool(true)).await?;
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
        let done_3 = block(async {
            let deadline = op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &world
                    .look_up("hermes_cli._early_recovery:_RESTORE_CLAIM_WAIT_SECONDS")
                    .await?,
            )
            .await?;
            while !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_lock_fd",
                        Args::new([fd.clone(), Val::Bool(true)]),
                    )
                    .await?,
                )
                .await?)
            {
                if ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    locals.give(Val::Bool(false)).await?;
                    return Ok(Flow::Return(Val::None));
                }
                call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
            }
            let mut done_4 = block(async {
                call(world, "os:ftruncate", Args::new([fd.clone(), Val::Int(0)])).await?;
                call(
                    world,
                    "os:write",
                    Args::new([
                        fd.clone(),
                        world
                            .call(
                                &{
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("pid=");
                                    shown_5 += &shown(
                                        world,
                                        &call(world, "os:getpid", Args::default()).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str("\n");
                                    Val::from(shown_5)
                                },
                                "encode",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let done_7 = block(async {
                locals.give(Val::Bool(true)).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_8 = block(async {
                call(
                    world,
                    "hermes_cli._early_recovery:_lock_fd",
                    Args::new([fd.clone(), Val::Bool(false)]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_7? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_9 = block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_git_program`
fn git_program(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let arg0 = locals.take("arg0");
        let mut name = world
            .call(
                &item(
                    world,
                    &call(
                        world,
                        "re:split",
                        Args::new([
                            text("[\\\\/]"),
                            world.call(&arg0, "strip", Args::default()).await?,
                        ]),
                    )
                    .await?,
                    &Val::Int(-1),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        name = world
            .call(&name, "removesuffix", Args::new([text(".exe")]))
            .await?;
        Ok(
            if (equal(world, &name, &text("git")).await?)
                || world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([text("git-")]))
                            .await?,
                    )
                    .await?
            {
                name.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli._early_recovery:_git_argv`
fn git_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmdline = locals.take("cmdline");
        if world
            .is_instance(&cmdline, &world.name("builtins:bytes")?)
            .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&cmdline, "split", Args::new([Val::from(vec![0])]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let a = thing_3;
                    if !world.is_true(&a).await? {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(&a, "decode", Args::new([text("utf-8"), text("replace")]))
                            .await?,
                    );
                }
                all_1
            }));
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &cmdline).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let a = thing_6;
                if !world.is_true(&a).await? {
                    continue;
                }
                all_4.push(call(world, "builtins:str", Args::new([a.clone()])).await?);
            }
            all_4
        }))
    })
}

/// `hermes_cli._early_recovery:_git_subcommand_of`
fn git_subcommand_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmdline = locals.take("cmdline");
        let args_ = call(
            world,
            "hermes_cli._early_recovery:_git_argv",
            Args::new([cmdline.clone()]),
        )
        .await?;
        let program = if world.is_true(&args_).await? {
            call(
                world,
                "hermes_cli._early_recovery:_git_program",
                Args::new([item(world, &args_, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        };
        if program.is_none() {
            return Ok(Val::None);
        }
        if !equal(world, &program, &text("git")).await? {
            return item(
                world,
                &program,
                &slice(
                    world,
                    call(world, "builtins:len", Args::new([text("git-")])).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await;
        }
        let it = call(
            world,
            "builtins:iter",
            Args::new([item(
                world,
                &args_,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?]),
        )
        .await?;
        let mut each_1 = Each::of(world, &it).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let arg = thing_2;
            if contains(
                world,
                &world
                    .look_up("hermes_cli._early_recovery:_GIT_VALUE_OPTIONS")
                    .await?,
                &arg,
            )
            .await?
            {
                call(world, "builtins:next", Args::new([it.clone(), Val::None])).await?;
            } else if !(world
                .is_true(
                    &world
                        .call(&arg, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?)
            {
                return Ok(arg.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_checkout_places`
fn checkout_places(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let mut places = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !!p.is_none() {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "posixpath:normpath",
                            Args::new([
                                call(world, "posixpath:abspath", Args::new([p.clone()])).await?
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        places = change(
            world,
            Op::Or,
            &places,
            &set(world, {
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &paths).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let p = thing_6;
                    if !!p.is_none() {
                        continue;
                    }
                    all_4.push(
                        call(
                            world,
                            "posixpath:normcase",
                            Args::new([
                                call(world, "posixpath:realpath", Args::new([p.clone()])).await?
                            ]),
                        )
                        .await?,
                    );
                }
                all_4
            })
            .await?,
        )
        .await?;
        call(
            world,
            "builtins:tuple",
            Args::new([call(world, "builtins:sorted", Args::new([places.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_cli._early_recovery:_path_within`
fn path_within(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let places = locals.take("places");
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([path.clone()])).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let lexical = call(
            world,
            "posixpath:normcase",
            Args::new([call(world, "posixpath:normpath", Args::new([path.clone()])).await?]),
        )
        .await?;
        let mut each_1 = Each::of(world, &places).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let place = thing_2;
            let mut done_3 = block(async {
                if equal(
                    world,
                    &call(
                        world,
                        "posixpath:commonpath",
                        Args::new([list(vec![lexical.clone(), place.clone()])]),
                    )
                    .await?,
                    &place,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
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
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli._early_recovery:git_works_in`
fn git_works_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.shared("cwd");
        let env = locals.take("env");
        let places = locals.shared("places");
        let inside = world.closure(
            "hermes_cli._early_recovery:git_works_in.<locals>.inside",
            &[],
            git_works_in_inside,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("cwd", &cwd), ("places", &places)],
        );
        if world.is_true(&cwd.get()).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_path_within",
                        Args::new([cwd.get(), places.get()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &args_,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let arg = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &inside,
                            "__call__",
                            Args::new([
                                if world
                                    .is_true(
                                        &world
                                            .call(&arg, "startswith", Args::new([text("-")]))
                                            .await?,
                                    )
                                    .await?
                                {
                                    item(
                                        world,
                                        &world
                                            .call(&arg, "partition", Args::new([text("=")]))
                                            .await?,
                                        &Val::Int(2),
                                    )
                                    .await?
                                } else {
                                    arg.clone()
                                },
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("hermes_cli._early_recovery:_GIT_LOCATION_ENV")
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let key = thing_6;
                if (world
                    .is_true(
                        &world
                            .call(
                                &inside,
                                "__call__",
                                Args::new([world
                                    .call(
                                        &{
                                            let first_7 = env.clone();
                                            if world.is_true(&first_7).await? {
                                                first_7
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([key.clone(), text("")]),
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `hermes_cli._early_recovery:git_works_in.<locals>.inside`
fn git_works_in_inside(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        let cwd = locals.shared("cwd");
        let places = locals.shared("places");
        if !world.is_true(&value).await? {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([value.clone()])).await?)
            .await?)
        {
            if !world.is_true(&cwd.get()).await? {
                return Ok(Val::Bool(false));
            }
            value = call(
                world,
                "posixpath:join",
                Args::new([cwd.get(), value.clone()]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli._early_recovery:_path_within",
            Args::new([value.clone(), places.get()]),
        )
        .await
    })
}

/// `hermes_cli._early_recovery:_could_write`
fn could_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let uid = locals.take("uid");
        let git_dir = locals.take("git_dir");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:stat", Args::new([git_dir.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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
            let first_4 = Val::Bool(uid.is_none());
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = Val::Bool(
                        contains(
                            world,
                            &Val::tuple([Val::Int(0), world.get(&st, "st_uid").await?]),
                            &uid,
                        )
                        .await?,
                    );
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([op(
                                world,
                                Op::And,
                                &world.get(&st, "st_mode").await?,
                                &Val::Int(18),
                            )
                            .await?]),
                        )
                        .await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli._early_recovery:_held_open`
fn held_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let any_git = locals.take("any_git");
        if world
            .is_true(
                &world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "hermes_cli._early_recovery:Path",
                                    Args::new([text("/proc")]),
                                )
                                .await?,
                                &text("self"),
                            )
                            .await?,
                            &text("fd"),
                        )
                        .await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli._early_recovery:_held_open_proc",
                Args::new([path.clone(), root.clone(), any_git.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli._early_recovery:_held_open_lsof",
            Args::new([path.clone(), root.clone(), any_git.clone()]),
        )
        .await
    })
}

/// `hermes_cli._early_recovery:_counts_as_holder`
fn counts_as_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let any_git = locals.take("any_git");
        let sub = call(
            world,
            "hermes_cli._early_recovery:_git_subcommand_of",
            Args::new([args_.clone()]),
        )
        .await?;
        Ok({
            let first_2 = Val::Bool(
                !contains(
                    world,
                    &world
                        .look_up("hermes_cli._early_recovery:_NEVER_LOCKS")
                        .await?,
                    &sub,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = any_git.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            !contains(
                                world,
                                &world
                                    .look_up("hermes_cli._early_recovery:_READER_GIT")
                                    .await?,
                                &sub,
                            )
                            .await?,
                        )
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli._early_recovery:_exited`
fn exited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid_dir = locals.take("pid_dir");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &pid_dir, &text("cmdline")).await?,
                                "read_bytes",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        !(world
                            .is_true(&world.call(&pid_dir, "exists", Args::default()).await?)
                            .await?),
                    )));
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

/// `hermes_cli._early_recovery:_held_open_proc`
fn held_open_proc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let any_git = locals.take("any_git");
        let proc = call(
            world,
            "hermes_cli._early_recovery:Path",
            Args::new([text("/proc")]),
        )
        .await?;
        let target = call(world, "posixpath:realpath", Args::new([path.clone()])).await?;
        let places = if !root.is_none() {
            call(
                world,
                "hermes_cli._early_recovery:_checkout_places",
                Args::new([root.clone(), world.get(&path, "parent").await?]),
            )
            .await?
        } else {
            Val::None
        };
        let mut unknowable = Val::Bool(false);
        let name = world.closure(
            "hermes_cli._early_recovery:_held_open_proc.<locals>.name",
            &[],
            held_open_proc_name,
            vec![
                Param {
                    name: "args",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "pid_dir",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let mut args_ = Val::None;
        let mut uid = Val::None;
        let mut comm = Val::None;
        let mut cwd = Val::None;
        let mut env = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&proc, "glob", Args::new([text("[0-9]*")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid_dir = thing_2;
            let mut done_3 = block(async {
                if {
                    let mut found_7 = false;
                    let mut each_9 = Each::of(
                        world,
                        &call(
                            world,
                            "os:scandir",
                            Args::new([op(world, Op::Div, &pid_dir, &text("fd")).await?]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let entry = thing_10;
                        if (equal(
                            world,
                            &call(
                                world,
                                "os:readlink",
                                Args::new([world.get(&entry, "path").await?]),
                            )
                            .await?,
                            &target,
                        )
                        .await?)
                        {
                            found_7 = true;
                            break 'search_8;
                        }
                    }
                    found_7
                } {
                    let mut done_4 = block(async {
                        args_ = call(
                            world,
                            "hermes_cli._early_recovery:_git_argv",
                            Args::new([world
                                .call(
                                    &op(world, Op::Div, &pid_dir, &text("cmdline")).await?,
                                    "read_bytes",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_5) = &done_4 {
                        let error_5 = error_5.clone();
                        if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                            done_4 = block(async {
                                args_ = list(vec![]);
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli._early_recovery:_Holder",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("pid ");
                                shown_6 +=
                                    &shown(world, &world.get(&pid_dir, "name").await?, ' ', "")
                                        .await?;
                                shown_6.push_str(" (");
                                shown_6 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &name,
                                            "__call__",
                                            Args::new([args_.clone(), pid_dir.clone()]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_6.push_str(")");
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                    ));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_3 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if places.is_none() {
                continue;
            }
            let mut done_12 = block(async {
                uid = world
                    .get(
                        &world.call(&pid_dir, "stat", Args::default()).await?,
                        "st_uid",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
                    done_12 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut done_14 = block(async {
                args_ = call(
                    world,
                    "hermes_cli._early_recovery:_git_argv",
                    Args::new([world
                        .call(
                            &op(world, Op::Div, &pid_dir, &text("cmdline")).await?,
                            "read_bytes",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                comm = world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &op(world, Op::Div, &pid_dir, &text("comm")).await?,
                                        "read_bytes",
                                        Args::default(),
                                    )
                                    .await?,
                                "decode",
                                Args::new([text("ascii"), text("replace")]),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_14 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:OSError")?).await? {
                    done_14 = block(async {
                        if world
                            .is_true(&world.call(&pid_dir, "exists", Args::default()).await?)
                            .await?
                            && world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli._early_recovery:_could_write",
                                        Args::new([uid.clone(), world.get(&path, "parent").await?]),
                                    )
                                    .await?,
                                )
                                .await?
                        {
                            unknowable = Val::Bool(true);
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_14? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !world.is_true(&args_).await? {
                continue;
            }
            if (call(
                world,
                "hermes_cli._early_recovery:_git_program",
                Args::new([item(world, &args_, &Val::Int(0)).await?]),
            )
            .await?
            .is_none())
                && (call(
                    world,
                    "hermes_cli._early_recovery:_git_program",
                    Args::new([comm.clone()]),
                )
                .await?
                .is_none())
            {
                continue;
            }
            if (equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&pid_dir, "name").await?]),
                )
                .await?,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_counts_as_holder",
                            Args::new([args_.clone(), any_git.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            let mut done_16 = block(async {
                cwd = world
                    .call(
                        &call(
                            world,
                            "os:readlink",
                            Args::new([op(world, Op::Div, &pid_dir, &text("cwd")).await?]),
                        )
                        .await?,
                        "removesuffix",
                        Args::new([text(" (deleted)")]),
                    )
                    .await?;
                env = call(
                    world,
                    "builtins:dict",
                    Args::new([list({
                        let mut all_17 = Vec::new();
                        let mut each_18 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &op(world, Op::Div, &pid_dir, &text("environ")).await?,
                                            "read_bytes",
                                            Args::default(),
                                        )
                                        .await?,
                                    "split",
                                    Args::new([Val::from(vec![0])]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_19) = each_18.next(world).await? {
                            let entry = thing_19;
                            if !world.is_true(&entry).await? {
                                continue;
                            }
                            all_17.push(
                                item(
                                    world,
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &entry,
                                                    "decode",
                                                    Args::new([text("utf-8"), text("replace")]),
                                                )
                                                .await?,
                                            "partition",
                                            Args::new([text("=")]),
                                        )
                                        .await?,
                                    &slice(world, Val::None, Val::None, Val::Int(2)).await?,
                                )
                                .await?,
                            );
                        }
                        all_17
                    })]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_20) = &done_16 {
                let error_20 = error_20.clone();
                if takes(world, &error_20, &world.name("builtins:OSError")?).await? {
                    done_16 = block(async {
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli._early_recovery:_exited",
                                    Args::new([pid_dir.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            return Ok(Flow::Continue);
                        }
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli._early_recovery:git_works_in",
                                    Args::new([
                                        args_.clone(),
                                        Val::None,
                                        Val::None,
                                        places.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            return Ok(Flow::Return(
                                call(
                                    world,
                                    "hermes_cli._early_recovery:_Holder",
                                    Args::new([{
                                        let mut shown_21 = String::new();
                                        shown_21.push_str("pid ");
                                        shown_21 += &shown(
                                            world,
                                            &world.get(&pid_dir, "name").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_21.push_str(" (");
                                        shown_21 += &shown(
                                            world,
                                            &world
                                                .call(
                                                    &name,
                                                    "__call__",
                                                    Args::new([args_.clone(), pid_dir.clone()]),
                                                )
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_21.push_str(")");
                                        Val::from(shown_21)
                                    }]),
                                )
                                .await?,
                            ));
                        }
                        if world
                            .is_true(&world.call(&pid_dir, "exists", Args::default()).await?)
                            .await?
                            && world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli._early_recovery:_could_write",
                                        Args::new([uid.clone(), world.get(&path, "parent").await?]),
                                    )
                                    .await?,
                                )
                                .await?
                        {
                            unknowable = Val::Bool(true);
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_16? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:git_works_in",
                        Args::new([args_.clone(), cwd.clone(), env.clone(), places.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return call(
                    world,
                    "hermes_cli._early_recovery:_Holder",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("pid ");
                        shown_22 +=
                            &shown(world, &world.get(&pid_dir, "name").await?, ' ', "").await?;
                        shown_22.push_str(" (");
                        shown_22 += &shown(
                            world,
                            &world
                                .call(
                                    &name,
                                    "__call__",
                                    Args::new([args_.clone(), pid_dir.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_22.push_str(")");
                        Val::from(shown_22)
                    }]),
                )
                .await;
            }
        }
        Ok(if world.is_true(&unknowable).await? {
            Val::None
        } else {
            Val::Bool(false)
        })
    })
}

/// `hermes_cli._early_recovery:_held_open_proc.<locals>.name`
fn held_open_proc_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let pid_dir = locals.take("pid_dir");
        if world.is_true(&args_).await? {
            return world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        all_1.push(
                            call(
                                world,
                                "posixpath:basename",
                                Args::new([item(world, &args_, &Val::Int(0)).await?]),
                            )
                            .await?,
                        );
                        all_1.extend(
                            world
                                .items(
                                    &item(
                                        world,
                                        &args_,
                                        &slice(world, Val::Int(1), Val::Int(3), Val::None).await?,
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_1
                    })]),
                )
                .await;
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &op(world, Op::Div, &pid_dir, &text("comm")).await?,
                                        "read_bytes",
                                        Args::default(),
                                    )
                                    .await?,
                                "decode",
                                Args::new([text("ascii"), text("replace")]),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(text("?")));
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

/// `hermes_cli._early_recovery:_held_open_lsof`
fn held_open_lsof(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let any_git = locals.take("any_git");
        let shutil = world.look_up("shutil").await?;
        let lsof = {
            let first_5 = world
                .call(&shutil, "which", Args::new([text("lsof")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let mut found_1 = None;
                    let mut each_3 = Each::of(
                        world,
                        &Val::tuple([text("/usr/sbin/lsof"), text("/usr/bin/lsof")]),
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let p = thing_4;
                        if !(world
                            .is_true(
                                &call(world, "posixpath:isfile", Args::new([p.clone()])).await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        found_1 = Some(p.clone());
                        break 'search_2;
                    }
                    match found_1 {
                        Some(found_1) => found_1,
                        None => Val::None,
                    }
                }
            }
        };
        if lsof.is_none() {
            return Ok(Val::None);
        }
        let mut found = Val::None;
        let mut done_6 = block(async {
            found = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    lsof.clone(),
                    text("-F"),
                    text("pc"),
                    text("--"),
                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(20))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("check", Val::Bool(false)),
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
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let pids = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&found, "stdout").await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let line = thing_10;
                if !(world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("p")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_8.push(
                    item(
                        world,
                        &line,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                );
            }
            all_8
        });
        if world.is_true(&pids).await? {
            let names = list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&found, "stdout").await?,
                            "splitlines",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let line = thing_13;
                    if !(world
                        .is_true(
                            &world
                                .call(&line, "startswith", Args::new([text("c")]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_11.push(
                        item(
                            world,
                            &line,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?,
                    );
                }
                all_11
            });
            return call(
                world,
                "hermes_cli._early_recovery:_Holder",
                Args::new([{
                    let mut shown_14 = String::new();
                    shown_14.push_str("pid ");
                    shown_14 +=
                        &shown(world, &item(world, &pids, &Val::Int(0)).await?, ' ', "").await?;
                    shown_14.push_str(" (");
                    shown_14 += &shown(
                        world,
                        &if world.is_true(&names).await? {
                            item(world, &names, &Val::Int(0)).await?
                        } else {
                            text("?")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str(")");
                    Val::from(shown_14)
                }]),
            )
            .await;
        }
        if !contains(
            world,
            &Val::tuple([Val::Int(0), Val::Int(1)]),
            &world.get(&found, "returncode").await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(if root.is_none() {
            Val::Bool(false)
        } else {
            call(
                world,
                "hermes_cli._early_recovery:_ps_git_holder",
                Args::new([
                    lsof.clone(),
                    world.get(&path, "parent").await?,
                    root.clone(),
                    any_git.clone(),
                ]),
            )
            .await?
        })
    })
}

/// `hermes_cli._early_recovery:_lsof_cwds`
fn lsof_cwds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lsof = locals.take("lsof");
        let pids = locals.take("pids");
        let mut out = Val::None;
        let mut done_1 = block(async {
            out = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    lsof.clone(),
                    text("-a"),
                    text("-d"),
                    text("cwd"),
                    text("-F"),
                    text("pn"),
                    text("-p"),
                    world
                        .call(&text(","), "join", Args::new([pids.clone()]))
                        .await?,
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(20))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("check", Val::Bool(false)),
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
                    world.look_up("subprocess:SubprocessError").await?,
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
        if !contains(
            world,
            &Val::tuple([Val::Int(0), Val::Int(1)]),
            &world.get(&out, "returncode").await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let cwds = NewDict::default().done();
        let mut pid = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &world.get(&out, "stdout").await?,
                    "splitlines",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("p")]))
                        .await?,
                )
                .await?
            {
                pid = item(
                    world,
                    &line,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
            } else if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("n")]))
                        .await?,
                )
                .await?
                && !pid.is_none()
            {
                put_item(
                    world,
                    &cwds,
                    &pid,
                    item(
                        world,
                        &line,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(cwds.clone())
    })
}

/// `hermes_cli._early_recovery:_still_running`
fn still_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ProcessLookupError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli._early_recovery:_ps_git_holder`
fn ps_git_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lsof = locals.take("lsof");
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let any_git = locals.take("any_git");
        let shutil = world.look_up("shutil").await?;
        let ps_bin = Shared::of({
            let first_5 = world
                .call(&shutil, "which", Args::new([text("ps")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let mut found_1 = None;
                    let mut each_3 =
                        Each::of(world, &Val::tuple([text("/bin/ps"), text("/usr/bin/ps")]))
                            .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let p = thing_4;
                        if !(world
                            .is_true(
                                &call(world, "posixpath:isfile", Args::new([p.clone()])).await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        found_1 = Some(p.clone());
                        break 'search_2;
                    }
                    match found_1 {
                        Some(found_1) => found_1,
                        None => Val::None,
                    }
                }
            }
        });
        if ps_bin.get().is_none() {
            return Ok(Val::None);
        }
        let ps = world.closure(
            "hermes_cli._early_recovery:_ps_git_holder.<locals>.ps",
            &[],
            ps_git_holder_ps,
            vec![Param {
                name: "columns",
                kind: "*",
                default: None,
            }],
            &[("ps_bin", &ps_bin)],
        );
        let named = world
            .call(
                &ps,
                "__call__",
                Args::new([text("pid"), text("uid"), text("comm")]),
            )
            .await?;
        let commands = world
            .call(&ps, "__call__", Args::new([text("pid"), text("command")]))
            .await?;
        if named.is_none() || commands.is_none() {
            return Ok(Val::None);
        }
        let argv = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(world, &commands).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let row_2 = thing_8;
                if !(equal(
                    world,
                    &call(world, "builtins:len", Args::new([row_2.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
                {
                    continue;
                }
                new_6.put(
                    item(world, &row_2, &Val::Int(0)).await?,
                    world
                        .call(
                            &item(world, &row_2, &Val::Int(1)).await?,
                            "split",
                            Args::default(),
                        )
                        .await?,
                );
            }
            new_6.done()
        };
        let candidates = NewDict::default().done();
        let mut args_ = Val::None;
        let mut each_9 = Each::of(world, &named).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let row = thing_10;
            if (!equal(
                world,
                &call(world, "builtins:len", Args::new([row.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &item(world, &row, &Val::Int(0)).await?,
                                "isdigit",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &row, &Val::Int(1)).await?,
                                    "isdigit",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                || (equal(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?)
            {
                continue;
            }
            if (call(
                world,
                "hermes_cli._early_recovery:_git_program",
                Args::new([item(world, &row, &Val::Int(2)).await?]),
            )
            .await?
            .is_none())
                && !(world
                    .is_true(
                        &world
                            .call(
                                &argv,
                                "get",
                                Args::new([item(world, &row, &Val::Int(0)).await?]),
                            )
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli._early_recovery:_git_program",
                                Args::new([item(
                                    world,
                                    &item(world, &argv, &item(world, &row, &Val::Int(0)).await?)
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?)
            {
                continue;
            }
            args_ = {
                let first_11 = world
                    .call(
                        &argv,
                        "get",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    list(vec![item(world, &row, &Val::Int(2)).await?])
                }
            };
            if call(
                world,
                "hermes_cli._early_recovery:_git_program",
                Args::new([item(world, &args_, &Val::Int(0)).await?]),
            )
            .await?
            .is_none()
            {
                args_ = list(vec![item(world, &row, &Val::Int(2)).await?]);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_could_write",
                        Args::new([
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &row, &Val::Int(1)).await?]),
                            )
                            .await?,
                            git_dir.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_counts_as_holder",
                            Args::new([args_.clone(), any_git.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                let new_12 = args_.clone();
                put_item(
                    world,
                    &candidates,
                    &item(world, &row, &Val::Int(0)).await?,
                    new_12,
                )
                .await?;
            }
        }
        if !world.is_true(&candidates).await? {
            return Ok(Val::Bool(false));
        }
        let cwds = call(
            world,
            "hermes_cli._early_recovery:_lsof_cwds",
            Args::new([
                lsof.clone(),
                call(world, "builtins:sorted", Args::new([candidates.clone()])).await?,
            ]),
        )
        .await?;
        if cwds.is_none() {
            return Ok(Val::None);
        }
        let places = call(
            world,
            "hermes_cli._early_recovery:_checkout_places",
            Args::new([root.clone(), git_dir.clone()]),
        )
        .await?;
        let mut each_13 = Each::of(
            world,
            &world.call(&candidates, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            let pid = part_15;
            args_ = part_16;
            let cwd = world.call(&cwds, "get", Args::new([pid.clone()])).await?;
            if cwd.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_still_running",
                            Args::new([
                                call(world, "builtins:int", Args::new([pid.clone()])).await?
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
                        "hermes_cli._early_recovery:git_works_in",
                        Args::new([args_.clone(), cwd.clone(), Val::None, places.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return call(
                    world,
                    "hermes_cli._early_recovery:_Holder",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17.push_str("pid ");
                        shown_17 += &shown(world, &pid, ' ', "").await?;
                        shown_17.push_str(" (");
                        shown_17 += &shown(
                            world,
                            &world
                                .call(
                                    &text(" "),
                                    "join",
                                    Args::new([list({
                                        let mut all_18 = Vec::new();
                                        all_18.push(
                                            call(
                                                world,
                                                "posixpath:basename",
                                                Args::new([
                                                    item(world, &args_, &Val::Int(0)).await?
                                                ]),
                                            )
                                            .await?,
                                        );
                                        all_18.extend(
                                            world
                                                .items(
                                                    &item(
                                                        world,
                                                        &args_,
                                                        &slice(
                                                            world,
                                                            Val::Int(1),
                                                            Val::Int(3),
                                                            Val::None,
                                                        )
                                                        .await?,
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                        );
                                        all_18
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_17.push_str(")");
                        Val::from(shown_17)
                    }]),
                )
                .await;
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli._early_recovery:_ps_git_holder.<locals>.ps`
fn ps_git_holder_ps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let columns = locals.take("columns");
        let ps_bin = locals.shared("ps_bin");
        let mut out = Val::None;
        let mut done_1 = block(async {
            out = call(
                world,
                "subprocess:run",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    all_2.push(ps_bin.get());
                    all_2.push(text("-A"));
                    all_2.extend(
                        world
                            .items(
                                &world
                                    .iterator(&list({
                                        let mut all_3 = Vec::new();
                                        let mut each_4 = Each::of(world, &columns).await?;
                                        while let Some(thing_5) = each_4.next(world).await? {
                                            let c = thing_5;
                                            all_3.push({
                                                let mut shown_6 = String::new();
                                                shown_6.push_str("-o");
                                                shown_6 += &shown(world, &c, ' ', "").await?;
                                                shown_6.push_str("=");
                                                Val::from(shown_6)
                                            });
                                        }
                                        all_3
                                    }))
                                    .await?,
                            )
                            .await?,
                    );
                    all_2
                })])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(20))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("check", Val::Bool(false)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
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
        if !equal(world, &world.get(&out, "returncode").await?, &Val::Int(0)).await? {
            return Ok(Val::None);
        }
        Ok(list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&out, "stdout").await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let line = thing_10;
                if !(world
                    .is_true(&world.call(&line, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_8.push(
                    world
                        .call(
                            &line,
                            "split",
                            Args::new([
                                Val::None,
                                op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:len", Args::new([columns.clone()]))
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                );
            }
            all_8
        }))
    })
}

/// `hermes_cli._early_recovery:_index_lock_holder`
fn index_lock_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let held = if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            Val::None
        } else {
            call(
                world,
                "hermes_cli._early_recovery:_held_open",
                Args::new([
                    op(world, Op::Div, &git_dir, &text("index.lock")).await?,
                    root.clone(),
                ]),
            )
            .await?
        };
        Ok(
            if world
                .is_instance(
                    &held,
                    &world.look_up("hermes_cli._early_recovery:_Holder").await?,
                )
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("a running git (");
                    shown_1 += &shown(world, &held, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }
            } else {
                text("a running git")
            },
        )
    })
}

/// `hermes_cli._early_recovery:_release_dead_lock`
fn release_dead_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let root = locals.take("root");
        let any_git = locals.take("any_git");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &Val::Int(5),
        )
        .await?;
        while world
            .is_true(&world.call(&lock, "exists", Args::default()).await?)
            .await?
        {
            let held =
                if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                    Val::None
                } else {
                    call(
                        world,
                        "hermes_cli._early_recovery:_held_open",
                        Args::new([lock.clone(), root.clone()]).with("any_git", any_git.clone()),
                    )
                    .await?
                };
            if matches!(held.clone(), Val::Bool(false))
                || (equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
            {
                let mut done_1 = block(async {
                    world.call(&lock, "unlink", Args::default()).await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                        done_1 = block(async {
                            return Ok(Flow::Return(Val::Bool(true)));
                        })
                        .await;
                    } else if takes(world, &error_2, &world.name("builtins:PermissionError")?)
                        .await?
                    {
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            } else if held.is_none() {
                return Ok(Val::Bool(false));
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.1)])).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli._early_recovery:write_durable_text`
fn write_durable_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let text_ = locals.take("text");
        let flags = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_WRONLY").await?,
                    &world.look_up("os:O_CREAT").await?,
                )
                .await?,
                &world.look_up("os:O_EXCL").await?,
            )
            .await?,
            &call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("os").await?, text("O_NOFOLLOW"), Val::Int(0)]),
            )
            .await?,
        )
        .await?;
        let mut tmp = Val::None;
        let mut fd = Val::None;
        loop {
            tmp = world
                .call(
                    &path,
                    "with_name",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                        shown_1.push_str(".");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &call(world, "os:urandom", Args::new([Val::Int(6)])).await?,
                                    "hex",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(".tmp");
                        Val::from(shown_1)
                    }]),
                )
                .await?;
            let mut done_2 = block(async {
                fd = call(
                    world,
                    "os:open",
                    Args::new([tmp.clone(), flags.clone(), Val::Int(420)]),
                )
                .await?;
                return Ok(Flow::Break);
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:FileExistsError")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let mut done_4 = block(async {
            let scope_5 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let handle = entered_7;
                world
                    .call(&handle, "write", Args::new([text_.clone()]))
                    .await?;
                world.call(&handle, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&handle, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            call(world, "os:replace", Args::new([tmp.clone(), path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_4 = block(async {
                    world
                        .call(
                            &tmp,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:restore_interrupted_pull`
fn restore_interrupted_pull(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let after_failure = locals.take("after_failure");
        let mut done_1 = block(async {
let root = if project_root.is_none() { call(world, "hermes_cli._early_recovery:_project_root", Args::default()).await? } else { project_root.clone() };
let marker = call(world, "hermes_cli._early_recovery:interrupted_pull_marker", Args::new([root.clone()])).await?;
if !(world.is_true(&world.call(&marker, "is_file", Args::default()).await?).await?) && !(world.is_true(&world.call(&op(world, Op::Div, &call(world, "hermes_cli._early_recovery:Path", Args::new([root.clone()])).await?, &world.look_up("hermes_cli._early_recovery:ZIP_SWAP_JOURNAL").await?).await?, "is_file", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&call(world, "hermes_cli._early_recovery:_pytest_owns_live_checkout", Args::new([root.clone()])).await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let busy_note = text("⚠ Not repairing the checkout now: {}. Launch again once it finishes.");
let mut busy = Val::None;
if world.is_true(&world.call(&op(world, Op::Div, &call(world, "hermes_cli._early_recovery:Path", Args::new([root.clone()])).await?, &world.look_up("hermes_cli._early_recovery:ZIP_SWAP_JOURNAL").await?).await?, "is_file", Args::default()).await?).await? {
let scope_2 = call(world, "hermes_cli._early_recovery:_checkout_custody", Args::new([call(world, "hermes_cli._early_recovery:Path", Args::new([root.clone()])).await?])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
busy = entered_4;
if world.is_true(&busy).await? {
call(world, "builtins:print", Args::new([world.call(&busy_note, "format", Args::new([busy.clone()])).await?]).with("file", world.look_up("sys:stderr").await?)).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let restore_interrupted_zip_swap = world.look_up("hermes_cli._early_recovery_zip:restore_interrupted_zip_swap").await?;
if world.is_true(&world.call(&restore_interrupted_zip_swap, "__call__", Args::new([root.clone()])).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
if !(world.is_true(&world.call(&marker, "is_file", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
let scope_5 = call(world, "hermes_cli._early_recovery:_restore_claim", Args::new([world.get(&marker, "parent").await?])).await?;
let entered_7 = enter(world, &scope_5).await?;
let done_6 = block(async {
let claimed = entered_7;
if !world.is_true(&claimed).await? {
if world.is_true(&after_failure).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
return Err(raised(world, &call(world, "builtins:SystemExit", Args::new([text("hermes: another Hermes launch is finishing an interrupted `hermes update`; launch again in a moment.")])).await?).await);
}
if !(world.is_true(&world.call(&marker, "is_file", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::Bool(true)));
}
let scope_8 = call(world, "hermes_cli._early_recovery:_checkout_custody", Args::new([call(world, "hermes_cli._early_recovery:Path", Args::new([root.clone()])).await?])).await?;
let entered_10 = enter(world, &scope_8).await?;
let done_9 = block(async {
busy = entered_10;
if world.is_true(&busy).await? {
call(world, "builtins:print", Args::new([world.call(&busy_note, "format", Args::new([busy.clone()])).await?]).with("file", world.look_up("sys:stderr").await?)).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
return Ok(Flow::Return(call(world, "hermes_cli._early_recovery:_restore_holding_claim", Args::new([root.clone(), marker.clone()]).with("after_failure", after_failure.clone())).await?));
}).await;
match leave(world, &scope_8, done_9).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_5, done_6).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_11.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12
                                .push_str("⚠ Could not check for an interrupted `hermes update`: ");
                            shown_12 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_12)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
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
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli._early_recovery:_checkout_custody`
fn checkout_custody(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut update_lock = Val::None;
        let mut done_1 = block(async {
            update_lock = world.look_up("hermes_cli.update_lock").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Cannot safely repair the interrupted update: checkout custody is unavailable (");
shown_3 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?, ' ', "").await?;
shown_3.push_str(": ");
shown_3 += &shown(world, &exc, ' ', "").await?;
shown_3.push_str("). The recovery marker was kept. Wait for any running update to finish; if this persists, repair the checkout before launching Hermes again.");
Val::from(shown_3) }])).await?, &exc).await);
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut holder = world
            .call(
                &update_lock,
                "_acquire_checkout",
                Args::new([call(
                    world,
                    "hermes_cli._early_recovery:Path",
                    Args::new([root.clone()]),
                )
                .await?]),
            )
            .await?;
        if !holder.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &update_lock,
                            "checkout_lock_held",
                            Args::new([call(
                                world,
                                "hermes_cli._early_recovery:Path",
                                Args::new([root.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            holder = world
                .call(
                    &update_lock,
                    "_acquire_checkout",
                    Args::new([call(
                        world,
                        "hermes_cli._early_recovery:Path",
                        Args::new([root.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !holder.is_none() {
            if !(world
                .is_true(
                    &world
                        .call(
                            &update_lock,
                            "checkout_lock_held",
                            Args::new([call(
                                world,
                                "hermes_cli._early_recovery:Path",
                                Args::new([root.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                locals.give(text("")).await?;
                return Ok(Val::None);
            }
            locals
                .give({
                    let first_4 = world
                        .call(&update_lock, "describe_holder", Args::new([holder.clone()]))
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("another update holds the checkout lock")
                    }
                })
                .await?;
            return Ok(Val::None);
        }
        let done_5 = block(async {
            locals.give(text("")).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_6 = block(async {
            world
                .call(&update_lock, "_release_checkout", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_6 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_claim_owner_alive`
fn claim_owner_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        let marker = locals.take("marker");
        let mut owner = Val::None;
        let mut done_1 = block(async {
            owner = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&fields, "get", Args::new([text("pid"), text("")]))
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
                    owner = Val::Int(-1);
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
        Ok({
            let first_4 = Val::Bool(
                !equal(
                    world,
                    &owner,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?,
            );
            if world.is_true(&first_4).await? {
                {
                    let first_3 = call(
                        world,
                        "hermes_cli._early_recovery:_pid_is_running",
                        Args::new([owner.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        Val::Bool(ordered(world, &op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &world.get(&world.call(&marker, "stat", Args::default()).await?, "st_mtime").await?).await?, &world.look_up("hermes_cli._early_recovery:_INTERRUPTED_PULL_MAX_AGE_SECONDS").await?, std::cmp::Ordering::is_lt).await?)
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `hermes_cli._early_recovery:_resume_killed_rollback`
fn resume_killed_rollback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let fields = locals.take("fields");
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let pre = locals.take("pre");
        let rollback = locals.take("rollback");
        let after_failure = locals.take("after_failure");
        let named = world
            .call(
                &git,
                "__call__",
                Args::new([text("symbolic-ref"), text("-q"), text("HEAD")]),
            )
            .await?;
        if (!contains(world, &fields, &text("ref")).await?)
            || (!equal(
                world,
                &if equal(world, &world.get(&named, "returncode").await?, &Val::Int(0)).await? {
                    world
                        .call(
                            &world.get(&named, "stdout").await?,
                            "strip",
                            Args::default(),
                        )
                        .await?
                } else {
                    text("")
                },
                &world
                    .call(
                        &item(world, &fields, &text("ref")).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            let ref_ = world
                .call(
                    &world
                        .call(
                            &world
                                .call(&fields, "get", Args::new([text("ref"), text("")]))
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "removeprefix",
                    Args::new([text("refs/heads/")]),
                )
                .await?;
            let back = if world.is_true(&ref_).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("`git -C ");
                    shown_1 += &shown(world, &root, ' ', "").await?;
                    shown_1.push_str(" checkout ");
                    shown_1 += &shown(world, &ref_, ' ', "").await?;
                    shown_1.push_str("`");
                    Val::from(shown_1)
                }
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("`git -C ");
                    shown_2 += &shown(world, &root, ' ', "").await?;
                    shown_2.push_str(" checkout --detach ");
                    shown_2 += &shown(
                        world,
                        &{
                            let first_3 = item(
                                world,
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &fields,
                                                "get",
                                                Args::new([text("target"), text("")]),
                                            )
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                &slice(world, Val::None, Val::Int(10), Val::None).await?,
                            )
                            .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                item(
                                    world,
                                    &pre,
                                    &slice(world, Val::None, Val::Int(10), Val::None).await?,
                                )
                                .await?
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("`");
                    Val::from(shown_2)
                }
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("⚠ An interrupted `hermes update` rollback to ");
                    shown_4 += &shown(
                        world,
                        &item(
                            world,
                            &pre,
                            &slice(world, Val::None, Val::Int(10), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(
                        " was not resumed: HEAD now names another branch. Switch back with ",
                    );
                    shown_4 += &shown(world, &back, ' ', "").await?;
                    shown_4.push_str(", then launch `hermes` again to finish it.");
                    Val::from(shown_4)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::None);
        }
        let reason = call(
            world,
            "hermes_cli._early_recovery:_redo_rollback_head",
            Args::new([
                git.clone(),
                git_dir.clone(),
                root.clone(),
                pre.clone(),
                rollback.clone(),
            ])
            .with("after_failure", after_failure.clone()),
        )
        .await?;
        if !reason.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("⚠ An interrupted `hermes update` rollback to ");
                    shown_5 += &shown(
                        world,
                        &item(
                            world,
                            &pre,
                            &slice(world, Val::None, Val::Int(10), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str(" cannot resume yet (");
                    shown_5 += &shown(world, &reason, ' ', "").await?;
                    shown_5.push_str("); the next launch retries.");
                    Val::from(shown_5)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli._early_recovery:_read_head",
            Args::new([git.clone()]),
        )
        .await
    })
}

/// `hermes_cli._early_recovery:_advise_killed_merge`
fn advise_killed_merge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let target = locals.take("target");
        let stash = locals.take("stash");
        let merge_head = op(world, Op::Div, &git_dir, &text("MERGE_HEAD")).await?;
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._early_recovery:_merge_advice_shown")
                    .await?,
            )
            .await?)
            && world
                .is_true(&world.call(&merge_head, "is_file", Args::default()).await?)
                .await?
            && (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &merge_head,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &target,
            )
            .await?)
        {
            put_global(
                world,
                "hermes_cli._early_recovery",
                "_merge_advice_shown",
                Val::Bool(true),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_1 = String::new();
                        shown_1.push_str(
                            "⚠ A killed `hermes update` left its merge unfinished. Run `git -C ",
                        );
                        shown_1 += &shown(world, &root, ' ', "").await?;
                        shown_1.push_str(" merge --abort`, then launch again.");
                        Val::from(shown_1)
                    },
                    &if world.is_true(&stash).await? {
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str(" Your local changes are in its stash (");
                            shown_2 += &shown(world, &stash, ' ', "").await?;
                            shown_2.push_str(").");
                            Val::from(shown_2)
                        }
                    } else {
                        text("")
                    },
                )
                .await?])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_custody_git`
fn custody_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let recorded = locals.take("recorded");
        let executable = Shared::of(
            call(
                world,
                "hermes_cli._early_recovery:_git_executable",
                Args::new([recorded.clone()]),
            )
            .await?,
        );
        let run_git = Shared::of(Val::None);
        let mut done_1 = block(async {
            run_git.set(world.look_up("hermes_cli.update_custody:run_git").await?);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Cannot safely repair the interrupted update: child custody is unavailable (");
shown_3 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?, ' ', "").await?;
shown_3.push_str(": ");
shown_3 += &shown(world, &exc, ' ', "").await?;
shown_3.push_str("). The recovery marker was kept. Repair the checkout before launching Hermes again.");
Val::from(shown_3) }])).await?, &exc).await);
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let git = world.closure(
            "hermes_cli._early_recovery:_custody_git.<locals>.git",
            &[],
            custody_git_git,
            vec![
                Param {
                    name: "args",
                    kind: "*",
                    default: None,
                },
                Param {
                    name: "stdin",
                    kind: "=",
                    default: Some(Val::None),
                },
                Param {
                    name: "text",
                    kind: "=",
                    default: Some(Val::Bool(true)),
                },
            ],
            &[
                ("executable", &executable),
                ("root", &root),
                ("run_git", &run_git),
            ],
        );
        Ok(git.clone())
    })
}

/// `hermes_cli._early_recovery:_custody_git.<locals>.git`
fn custody_git_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let stdin = locals.take("stdin");
        let text_ = locals.take("text");
        let executable = locals.shared("executable");
        let root = locals.shared("root");
        let run_git = locals.shared("run_git");
        let base = list(vec![
            executable.get(),
            text("--literal-pathspecs"),
            text("-C"),
            call(world, "builtins:str", Args::new([root.get()])).await?,
        ]);
        let kwargs = call(
            world,
            "builtins:dict",
            Args::default()
                .with("input", stdin.clone())
                .with(
                    "cwd",
                    call(world, "builtins:str", Args::new([root.get()])).await?,
                )
                .with("capture_output", Val::Bool(true))
                .with("timeout", Val::Int(120))
                .with(
                    "stdin",
                    if !stdin.is_none() {
                        Val::None
                    } else {
                        world.look_up("subprocess:DEVNULL").await?
                    },
                )
                .all_named(
                    &if world.is_true(&text_).await? {
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("text"), Val::Bool(true));
                            new_1.put(text("encoding"), text("utf-8"));
                            new_1.put(text("errors"), text("replace"));
                            new_1.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?,
        )
        .await?;
        world
            .call(
                &run_git.get(),
                "__call__",
                Args::new([
                    base.clone(),
                    call(world, "builtins:list", Args::new([args_.clone()])).await?,
                ])
                .all_named(&kwargs, world)
                .await?,
            )
            .await
    })
}

/// `hermes_cli._early_recovery:_judge_index_lock`
fn judge_index_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        let marker = locals.take("marker");
        let root = locals.take("root");
        let after_failure = locals.take("after_failure");
        let git_dir = world.get(&marker, "parent").await?;
        let lock = op(world, Op::Div, &git_dir, &text("index.lock")).await?;
        let foreign_lock = {
            let first_1 = after_failure.clone();
            if world.is_true(&first_1).await? {
                world.call(&lock, "exists", Args::default()).await?
            } else {
                first_1
            }
        };
        if world.is_true(&foreign_lock).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_lock_predates_move",
                        Args::new([fields.clone(), lock.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli._early_recovery:_remember_foreign_lock",
                Args::new([marker.clone(), lock.clone()]),
            )
            .await?;
        }
        let known_foreign = {
            let first_2 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world
                            .call(&fields, "get", Args::new([text("foreign_lock"), text("")]))
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &item(world, &fields, &text("foreign_lock")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        &call(
                            world,
                            "hermes_cli._early_recovery:_lock_identity",
                            Args::new([lock.clone()]),
                        )
                        .await?,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        };
        let index_free = {
            let first_4 = foreign_lock.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = Val::Bool(!world.is_true(&known_foreign).await?);
                    if world.is_true(&first_3).await? {
                        call(
                            world,
                            "hermes_cli._early_recovery:_release_dead_lock",
                            Args::new([lock.clone(), root.clone()]),
                        )
                        .await?
                    } else {
                        first_3
                    }
                }
            }
        };
        Ok(Val::tuple([
            foreign_lock.clone(),
            known_foreign.clone(),
            index_free.clone(),
        ]))
    })
}

/// `hermes_cli._early_recovery:_read_head`
fn read_head(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let head = world
            .call(
                &git,
                "__call__",
                Args::new([text("rev-parse"), text("HEAD")]),
            )
            .await?;
        let oid = if equal(world, &world.get(&head, "returncode").await?, &Val::Int(0)).await? {
            world
                .call(&world.get(&head, "stdout").await?, "strip", Args::default())
                .await?
        } else {
            text("")
        };
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli._early_recovery:_OID").await?,
                        "fullmatch",
                        Args::new([oid.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(oid.clone());
        }
        let detail = {
            let first_2 = world
                .call(&world.get(&head, "stderr").await?, "strip", Args::default())
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("git printed ");
                    shown_1 += &shown(world, &oid, 'r', "").await?;
                    shown_1.push_str(", exit ");
                    shown_1 +=
                        &shown(world, &world.get(&head, "returncode").await?, ' ', "").await?;
                    Val::from(shown_1)
                }
            }
        };
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3
                    .push_str("⚠ Could not read HEAD to repair an interrupted `hermes update` (");
                shown_3 += &shown(world, &detail, ' ', "").await?;
                shown_3.push_str("); the next launch retries.");
                Val::from(shown_3)
            }])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_retire_unattributable`
fn retire_unattributable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let marker = locals.take("marker");
        let pre = locals.take("pre");
        let target = locals.take("target");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli._early_recovery:_rollback_verified",
                    Args::new([git.clone(), git_dir.clone(), pre.clone()]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str(
                        "⚠ An interrupted `hermes update` left tracked files that differ from ",
                    );
                    shown_1 += &shown(
                        world,
                        &item(
                            world,
                            &pre,
                            &slice(world, Val::None, Val::Int(10), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" and commit ");
                    shown_1 += &shown(
                        world,
                        &item(
                            world,
                            &target,
                            &slice(world, Val::None, Val::Int(10), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" is gone; the marker was kept. Inspect `git -C ");
                    shown_1 += &shown(world, &root, ' ', "").await?;
                    shown_1.push_str(" status`, then `git -C ");
                    shown_1 += &shown(world, &root, ' ', "").await?;
                    shown_1.push_str(" checkout ");
                    shown_1 += &shown(
                        world,
                        &item(
                            world,
                            &pre,
                            &slice(world, Val::None, Val::Int(10), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" -- <file>` for each file the update wrote.");
                    Val::from(shown_1)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::None);
        }
        world.call(&marker, "unlink", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("⚠ Ignoring a stale interrupted-update marker: commit ");
                shown_2 += &shown(
                    world,
                    &item(
                        world,
                        &target,
                        &slice(world, Val::None, Val::Int(10), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" is gone.");
                Val::from(shown_2)
            }])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_restore_holding_claim`
fn restore_holding_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let marker = locals.take("marker");
        let after_failure = locals.take("after_failure");
        let git_dir = world.get(&marker, "parent").await?;
        let fields = call(
            world,
            "builtins:dict",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &marker,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?,
                            "splitlines",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let line = thing_3;
                    all_1.push(
                        item(
                            world,
                            &world
                                .call(&line, "partition", Args::new([text("=")]))
                                .await?,
                            &slice(world, Val::None, Val::None, Val::Int(2)).await?,
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._early_recovery:_claim_owner_alive",
                    Args::new([fields.clone(), marker.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &world
                            .call(&fields, "get", Args::new([text("pre"), text("")]))
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &world
                            .call(&fields, "get", Args::new([text("target"), text("")]))
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let pre = part_4;
        let target = part_5;
        let stash = world
            .call(
                &world
                    .call(&fields, "get", Args::new([text("stash"), text("")]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let git = call(
            world,
            "hermes_cli._early_recovery:_custody_git",
            Args::new([
                root.clone(),
                world
                    .call(
                        &world
                            .call(&fields, "get", Args::new([text("git"), text("")]))
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let [part_6, part_7, part_8] = unpack(
            world,
            &call(
                world,
                "hermes_cli._early_recovery:_judge_index_lock",
                Args::new([fields.clone(), marker.clone(), root.clone()])
                    .with("after_failure", after_failure.clone()),
            )
            .await?,
        )
        .await?;
        let foreign_lock = part_6;
        let known_foreign = part_7;
        let index_free = part_8;
        let mut rollback = world
            .call(
                &world
                    .call(&fields, "get", Args::new([text("rollback"), text("")]))
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        rollback = if contains(
            world,
            &Val::tuple([text("branch"), text("detach")]),
            &rollback,
        )
        .await?
        {
            rollback.clone()
        } else {
            text("")
        };
        let mut head = call(
            world,
            "hermes_cli._early_recovery:_read_head",
            Args::new([git.clone()]),
        )
        .await?;
        if head.is_none() {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&rollback).await?
            && world.is_true(&pre).await?
            && world.is_true(&target).await?
            && (equal(world, &head, &target).await?)
        {
            head = call(
                world,
                "hermes_cli._early_recovery:_resume_killed_rollback",
                Args::new([
                    git.clone(),
                    fields.clone(),
                    git_dir.clone(),
                    root.clone(),
                    pre.clone(),
                    rollback.clone(),
                ])
                .with("after_failure", {
                    let first_9 = after_failure.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        known_foreign.clone()
                    }
                }),
            )
            .await?;
            if head.is_none() {
                return Ok(Val::Bool(false));
            }
        }
        if !world.is_true(&pre).await?
            || !world.is_true(&target).await?
            || (!equal(world, &head, &pre).await?)
        {
            world.call(&marker, "unlink", Args::default()).await?;
            return Ok(Val::Bool(false));
        }
        if {
            let mut found_10 = false;
            let mut each_12 = Each::of(
                world,
                &world
                    .look_up("hermes_cli._early_recovery:_GIT_OPERATION_IN_PROGRESS")
                    .await?,
            )
            .await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let name = thing_13;
                if (world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &git_dir, &name).await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_10 = true;
                    break 'search_11;
                }
            }
            found_10
        } {
            call(
                world,
                "hermes_cli._early_recovery:_advise_killed_merge",
                Args::new([git_dir.clone(), root.clone(), target.clone(), stash.clone()]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        if !world.is_true(&index_free).await? {
            call(world, "builtins:print", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("⚠ ");
shown_14 += &shown(world, &call(world, "hermes_cli._early_recovery:_index_lock_holder", Args::new([git_dir.clone(), root.clone()])).await?, ' ', "").await?;
shown_14.push_str(" holds the index after an interrupted `hermes update`; the next launch finishes the restore.");
Val::from(shown_14) }]).with("file", world.look_up("sys:stderr").await?)).await?;
            return Ok(Val::Bool(false));
        }
        let written = call(
            world,
            "hermes_cli._early_recovery:_paths_git_wrote",
            Args::new([git.clone(), root.clone(), pre.clone(), target.clone()]),
        )
        .await?;
        if written.is_none() {
            call(
                world,
                "hermes_cli._early_recovery:_retire_unattributable",
                Args::new([
                    git.clone(),
                    git_dir.clone(),
                    root.clone(),
                    marker.clone(),
                    pre.clone(),
                    target.clone(),
                ]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli._early_recovery:_put_back_written",
            Args::new([
                git.clone(),
                root.clone(),
                marker.clone(),
                written.clone(),
                pre.clone(),
                stash.clone(),
                rollback.clone(),
            ])
            .with("foreign_lock", foreign_lock.clone())
            .with("after_failure", after_failure.clone()),
        )
        .await
    })
}

/// `hermes_cli._early_recovery:_put_back_written`
fn put_back_written(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let root = locals.take("root");
        let marker = locals.take("marker");
        let written = locals.take("written");
        let pre = locals.take("pre");
        let stash = locals.take("stash");
        let rollback = locals.take("rollback");
        let foreign_lock = locals.take("foreign_lock");
        let after_failure = locals.take("after_failure");
        let [part_1, part_2, part_3, part_4] = unpack(world, &written).await?;
        let restore = part_1;
        let added = part_2;
        let new_dirs = part_3;
        let kept = part_4;
        if (world.is_true(&restore).await? || world.is_true(&added).await?)
            && world.is_true(&foreign_lock).await?
        {
            call(world, "builtins:print", Args::new([text("⚠ Another git holds the index, so the files the update already wrote cannot be put back now; the next launch restores them.")]).with("file", world.look_up("sys:stderr").await?)).await?;
            return Ok(Val::Bool(false));
        }
        if world.is_true(&restore).await? || world.is_true(&added).await? {
            call(world, "builtins:print", Args::new([op(world, Op::Add, &if world.is_true(&after_failure).await? { text("⚠ git stopped partway through writing the new code — ") } else { text("⚠ A previous `hermes update` was killed while git was writing the new code — ") }, &{ let mut shown_5 = String::new();
shown_5.push_str("restoring the checkout to ");
shown_5 += &shown(world, &item(world, &pre, &slice(world, Val::None, Val::Int(10), Val::None).await?).await?, ' ', "").await?;
shown_5.push_str("...");
Val::from(shown_5) }).await?]).with("file", world.look_up("sys:stderr").await?)).await?;
            let failed = call(
                world,
                "hermes_cli._early_recovery:_put_back_paths",
                Args::new([
                    git.clone(),
                    root.clone(),
                    restore.clone(),
                    added.clone(),
                    kept.clone(),
                ]),
            )
            .await?;
            if world.is_true(&failed).await? {
                let reason = item(
                    world,
                    &{
                        let first_6 = world
                            .call(
                                &world
                                    .call(
                                        &world.get(&failed, "stderr").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            list(vec![text("git failed")])
                        }
                    },
                    &Val::Int(-1),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("  ✗ Could not restore it automatically (");
                        shown_7 += &shown(world, &reason, ' ', "").await?;
                        shown_7.push_str("); the next launch retries.");
                        Val::from(shown_7)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
                return Ok(Val::Bool(false));
            }
        }
        let mut each_8 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([new_dirs.clone()])
                    .with(
                        "key",
                        world.closure(
                            "hermes_cli._early_recovery:_put_back_written.<locals>.<lambda>",
                            &[],
                            put_back_written_lambda,
                            vec![Param {
                                name: "d",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    )
                    .with("reverse", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let rel = thing_9;
            let scope_10 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_10).await?;
            let done_11 = block(async {
                world
                    .call(
                        &op(world, Op::Div, &root, &rel).await?,
                        "rmdir",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_10, done_11).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if world.is_true(&rollback).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_rollback_verified",
                        Args::new([
                            git.clone(),
                            world.get(&marker, "parent").await?,
                            pre.clone(),
                        ])
                        .with(
                            "owned",
                            call(world, "builtins:set", Args::new([restore.clone()])).await?,
                        ),
                    )
                    .await?,
                )
                .await?)
        {
            call(world, "builtins:print", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("  ✗ The rollback to ");
shown_12 += &shown(world, &item(world, &pre, &slice(world, Val::None, Val::Int(10), Val::None).await?).await?, ' ', "").await?;
shown_12.push_str(" is not verified yet (files the update wrote still differ); the next launch retries. Inspect `git -C ");
shown_12 += &shown(world, &root, ' ', "").await?;
shown_12.push_str(" status`.");
Val::from(shown_12) }]).with("file", world.look_up("sys:stderr").await?)).await?;
            return call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_13 = restore.clone();
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        added.clone()
                    }
                }]),
            )
            .await;
        }
        world.call(&marker, "unlink", Args::default()).await?;
        if !world.is_true(&restore).await? && !world.is_true(&added).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  ✓ Checkout restored; `hermes update` updates it again.",
            )])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        if world.is_true(&stash).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_14 = String::new();
                    shown_14.push_str("  Your local changes are still in the update's stash (");
                    shown_14 += &shown(world, &stash, ' ', "").await?;
                    shown_14.push_str(").");
                    Val::from(shown_14)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli._early_recovery:_put_back_written.<locals>.<lambda>`
fn put_back_written_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        Ok(world.call(&d, "count", Args::new([text("/")])).await?)
    })
}

/// `hermes_cli._early_recovery:_lock_identity`
fn lock_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = world.call(&lock, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&st, "st_ino").await?, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &world.get(&st, "st_mtime_ns").await?, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli._early_recovery:_lock_predates_move`
fn lock_predates_move(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        let lock = locals.take("lock");
        if !contains(world, &fields, &text("index_lock")).await? {
            return Ok(Val::Bool(true));
        }
        let before = world
            .call(
                &item(world, &fields, &text("index_lock")).await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([before.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &before,
                        &call(
                            world,
                            "hermes_cli._early_recovery:_lock_identity",
                            Args::new([lock.clone()]),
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

/// `hermes_cli._early_recovery:_remember_foreign_lock`
fn remember_foreign_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        let lock = locals.take("lock");
        let identity = call(
            world,
            "hermes_cli._early_recovery:_lock_identity",
            Args::new([lock.clone()]),
        )
        .await?;
        if !world.is_true(&identity).await? {
            return Ok(Val::None);
        }
        let lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &marker,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                if !(!(world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("foreign_lock=")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(line.clone());
            }
            all_1
        });
        call(
            world,
            "hermes_cli._early_recovery:write_durable_text",
            Args::new([
                marker.clone(),
                op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &text("\n"),
                            "join",
                            Args::new([list({
                                let mut all_4 = Vec::new();
                                all_4.extend(world.items(&lines).await?);
                                all_4.push({
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("foreign_lock=");
                                    shown_5 += &shown(world, &identity, ' ', "").await?;
                                    Val::from(shown_5)
                                });
                                all_4
                            })]),
                        )
                        .await?,
                    &text("\n"),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_redo_rollback_head`
fn redo_rollback_head(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let git_dir = locals.take("git_dir");
        let root = locals.take("root");
        let pre = locals.take("pre");
        let mode = locals.take("mode");
        let after_failure = locals.take("after_failure");
        let lock = op(world, Op::Div, &git_dir, &text("index.lock")).await?;
        if world
            .is_true(&world.call(&lock, "exists", Args::default()).await?)
            .await?
            && (world.is_true(&after_failure).await?
                || !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_release_dead_lock",
                            Args::new([lock.clone(), root.clone()]),
                        )
                        .await?,
                    )
                    .await?))
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli._early_recovery:_index_lock_holder",
                        Args::new([git_dir.clone(), root.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" may still hold .git/index.lock");
                Val::from(shown_1)
            });
        }
        if equal(world, &mode, &text("detach")).await? {
            let moved = world
                .call(
                    &git,
                    "__call__",
                    Args::new([
                        text("update-ref"),
                        text("--no-deref"),
                        text("HEAD"),
                        pre.clone(),
                    ]),
                )
                .await?;
            if !equal(world, &world.get(&moved, "returncode").await?, &Val::Int(0)).await? {
                return Ok({
                    let mut shown_2 = String::new();
                    shown_2.push_str("git update-ref failed: ");
                    shown_2 += &shown(
                        world,
                        &item(
                            world,
                            &{
                                let first_3 = world
                                    .call(
                                        &world
                                            .call(
                                                &world.get(&moved, "stderr").await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?,
                                        "splitlines",
                                        Args::default(),
                                    )
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    list(vec![text("?")])
                                }
                            },
                            &Val::Int(-1),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                });
            }
        }
        let reset = world
            .call(
                &git,
                "__call__",
                Args::new([text("reset"), text("-q"), pre.clone()]),
            )
            .await?;
        if !equal(world, &world.get(&reset, "returncode").await?, &Val::Int(0)).await? {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("git reset failed: ");
                shown_4 += &shown(
                    world,
                    &item(
                        world,
                        &{
                            let first_5 = world
                                .call(
                                    &world
                                        .call(
                                            &world.get(&reset, "stderr").await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "splitlines",
                                    Args::default(),
                                )
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                list(vec![text("?")])
                            }
                        },
                        &Val::Int(-1),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            });
        }
        let head = world
            .call(
                &git,
                "__call__",
                Args::new([text("rev-parse"), text("HEAD")]),
            )
            .await?;
        if (!equal(world, &world.get(&head, "returncode").await?, &Val::Int(0)).await?)
            || (!equal(
                world,
                &world
                    .call(&world.get(&head, "stdout").await?, "strip", Args::default())
                    .await?,
                &pre,
            )
            .await?)
        {
            return Ok(text("HEAD did not move back"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_rollback_verified`
fn rollback_verified(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let git_dir = locals.take("git_dir");
        let pre = locals.take("pre");
        let owned = locals.take("owned");
        let head = world
            .call(
                &git,
                "__call__",
                Args::new([text("rev-parse"), text("HEAD")]),
            )
            .await?;
        if (!equal(world, &world.get(&head, "returncode").await?, &Val::Int(0)).await?)
            || (!equal(
                world,
                &world
                    .call(&world.get(&head, "stdout").await?, "strip", Args::default())
                    .await?,
                &pre,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &git_dir, &text("index.lock")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let status = world
            .call(
                &git,
                "__call__",
                Args::new([
                    text("status"),
                    text("--porcelain"),
                    text("-z"),
                    text("--untracked-files=no"),
                    text("--no-renames"),
                ]),
            )
            .await?;
        let changed = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&status, "stdout").await?,
                        "split",
                        Args::new([text("\u{0}")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !world.is_true(&entry).await? {
                    continue;
                }
                all_1.push(
                    item(
                        world,
                        &entry,
                        &slice(world, Val::Int(3), Val::None, Val::None).await?,
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&status, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                && !(world
                    .is_true(&if owned.is_none() {
                        changed.clone()
                    } else {
                        op(world, Op::And, &changed, &owned).await?
                    })
                    .await?),
        ))
    })
}

/// `hermes_cli._early_recovery:_put_back_paths`
fn put_back_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let root = locals.take("root");
        let restore = locals.take("restore");
        let added = locals.take("added");
        let kept = locals.take("kept");
        let mut run = Val::None;
        if world.is_true(&restore).await? {
            run = world
                .call(
                    &git,
                    "__call__",
                    Args::new([
                        text("restore"),
                        text("--source=HEAD"),
                        text("--staged"),
                        text("--worktree"),
                        text("--pathspec-from-file=-"),
                        text("--pathspec-file-nul"),
                    ])
                    .with(
                        "stdin",
                        world
                            .call(&text("\u{0}"), "join", Args::new([restore.clone()]))
                            .await?,
                    ),
                )
                .await?;
            if world.is_true(&world.get(&run, "returncode").await?).await? {
                return Ok(run.clone());
            }
        }
        if world.is_true(&added).await? {
            run = world
                .call(
                    &git,
                    "__call__",
                    Args::new([
                        text("rm"),
                        text("-q"),
                        text("--cached"),
                        text("--ignore-unmatch"),
                        text("--pathspec-from-file=-"),
                        text("--pathspec-file-nul"),
                    ])
                    .with(
                        "stdin",
                        world
                            .call(&text("\u{0}"), "join", Args::new([added.clone()]))
                            .await?,
                    ),
                )
                .await?;
            let mut each_1 = Each::of(world, &added).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let rel = thing_2;
                if contains(world, &kept, &rel).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("  Kept ");
                            shown_3 += &shown(world, &rel, ' ', "").await?;
                            shown_3.push_str(" as ");
                            shown_3 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(
                                            world,
                                            "hermes_cli._early_recovery:_keep_aside",
                                            Args::new([op(world, Op::Div, &root, &rel).await?]),
                                        )
                                        .await?,
                                        "name",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str(": it may be your own file.");
                            Val::from(shown_3)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &op(world, Op::Div, &root, &rel).await?,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                }
            }
            if world.is_true(&world.get(&run, "returncode").await?).await? {
                return Ok(run.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_keep_aside`
fn keep_aside(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let file = locals.take("file");
        let mut n = Val::Int(1);
        let mut aside = Val::None;
        while world
            .is_true(
                &call(
                    world,
                    "posixpath:lexists",
                    Args::new([{
                        aside = world
                            .call(
                                &file,
                                "with_name",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &{
                                        let mut shown_1 = String::new();
                                        shown_1 += &shown(
                                            world,
                                            &world.get(&file, "name").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_1.push_str(".hermes-update-kept");
                                        Val::from(shown_1)
                                    },
                                    &if ordered(world, &n, &Val::Int(1), std::cmp::Ordering::is_gt)
                                        .await?
                                    {
                                        {
                                            let mut shown_2 = String::new();
                                            shown_2.push_str("-");
                                            shown_2 += &shown(world, &n, ' ', "").await?;
                                            Val::from(shown_2)
                                        }
                                    } else {
                                        text("")
                                    },
                                )
                                .await?]),
                            )
                            .await?;
                        aside.clone()
                    }]),
                )
                .await?,
            )
            .await?
        {
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
        }
        call(world, "os:rename", Args::new([file.clone(), aside.clone()])).await?;
        Ok(aside.clone())
    })
}

/// `hermes_cli._early_recovery:relaunch_after_restore`
fn relaunch_after_restore(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = list({
            let mut all_1 = Vec::new();
            all_1.push(world.look_up("sys:executable").await?);
            all_1.extend(
                world
                    .items(
                        &item(
                            world,
                            &world.look_up("sys:orig_argv").await?,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1
        });
        call(world, "sys:stdout.flush", Args::default()).await?;
        call(world, "sys:stderr.flush", Args::default()).await?;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut call_relaunched = Val::None;
            let mut done_2 = block(async {
                call_relaunched = world
                    .look_up("hermes_cli.update_lock:call_relaunched")
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:ImportError")?).await? {
                    done_2 = block(async {
                        call(
                            world,
                            "sys:exit",
                            Args::new([
                                call(world, "subprocess:call", Args::new([argv.clone()])).await?
                            ]),
                        )
                        .await?;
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
            call(
                world,
                "sys:exit",
                Args::new([world
                    .call(&call_relaunched, "__call__", Args::new([argv.clone()]))
                    .await?]),
            )
            .await?;
        }
        call(
            world,
            "os:execv",
            Args::new([world.look_up("sys:executable").await?, argv.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_pytest_owns_live_checkout`
fn pytest_owns_live_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        Ok(Val::Bool(
            (contains(
                world,
                &world.look_up("os:environ").await?,
                &text("PYTEST_CURRENT_TEST"),
            )
            .await?)
                && (equal(
                    world,
                    &root,
                    &world
                        .get(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli._early_recovery:Path",
                                        Args::new([world
                                            .look_up("hermes_cli._early_recovery:__file__")
                                            .await?]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                            "parent.parent",
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli._early_recovery:_missing_environment`
fn missing_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let runtime_facts_path = world.look_up("pm.environments:runtime_facts_path").await?;
        let selected_venv = world.look_up("pm.environments:selected_venv").await?;
        let site_packages = world.look_up("pm.environments:site_packages").await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&runtime_facts_path, "__call__", Args::new([root.clone()]))
                            .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &site_packages,
                                        "__call__",
                                        Args::new([world
                                            .call(
                                                &selected_venv,
                                                "__call__",
                                                Args::new([root.clone()]),
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli._early_recovery:_unadopted_payload_selection`
fn unadopted_payload_selection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let installerror = world.look_up("pm.package:InstallError").await?;
        let mut done_1 = block(async {
            let steward_desktop = world.look_up("hermes_cli.steward:STEWARD_DESKTOP").await?;
            let sealed_steward = world.look_up("hermes_cli.steward:sealed_steward").await?;
            let paths = world.look_up("pm.paths").await?;
            let payload_root = world.look_up("pm.environments:payload_root").await?;
            let runtime_facts_path = world.look_up("pm.environments:runtime_facts_path").await?;
            if !equal(
                world,
                &world.call(&root, "resolve", Args::default()).await?,
                &world
                    .call(
                        &world.call(&paths, "repo_root", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if (world
                .call(&payload_root, "__call__", Args::new([root.clone()]))
                .await?
                .is_none())
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &runtime_facts_path,
                                        "__call__",
                                        Args::new([root.clone()]),
                                    )
                                    .await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if !equal(
                world,
                &world
                    .call(&sealed_steward, "__call__", Args::new([root.clone()]))
                    .await?,
                &steward_desktop,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let launch_venv_is_current = world
                .look_up("hermes_cli.venv_sync:_launch_venv_is_current")
                .await?;
            let facts = world.look_up("pm.lock:Facts").await?;
            if world
                .call(
                    &world
                        .call(
                            &facts,
                            "__call__",
                            Args::new([world.call(&paths, "facts_path", Args::default()).await?]),
                        )
                        .await?,
                    "get",
                    Args::new([text("venv")]),
                )
                .await?
                .is_none()
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &launch_venv_is_current,
                                "__call__",
                                Args::new([world.call(&root, "resolve", Args::default()).await?]),
                            )
                            .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:ImportError")?,
                    installerror.clone(),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_count_failed_attempt`
fn count_failed_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        let json = world.look_up("json").await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let attempts = op(
                world,
                Op::Add,
                &call(
                    world,
                    "hermes_cli._early_recovery:_read_marker_attempts",
                    Args::new([marker.clone()]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            let mut body = world
                .call(
                    &marker,
                    "read_text",
                    Args::default()
                        .with("encoding", text("utf-8-sig"))
                        .with("errors", text("replace")),
                )
                .await?;
            if {
                let mut found_8 = false;
                let mut each_10 = Each::of(
                    world,
                    &world.call(&body, "splitlines", Args::default()).await?,
                )
                .await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let line = thing_11;
                    if (world
                        .is_true(
                            &world
                                .call(&line, "startswith", Args::new([text("pid=")]))
                                .await?,
                        )
                        .await?)
                    {
                        found_8 = true;
                        break 'search_9;
                    }
                }
                found_8
            } {
                let lines = list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world.call(&body, "splitlines", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let line = thing_5;
                        if !(!(world
                            .is_true(
                                &world
                                    .call(&line, "startswith", Args::new([text("attempts=")]))
                                    .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_3.push(line.clone());
                    }
                    all_3
                });
                body = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &text("\n"),
                            "join",
                            Args::new([list({
                                let mut all_6 = Vec::new();
                                all_6.extend(world.items(&lines).await?);
                                all_6.push({
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("attempts=");
                                    shown_7 += &shown(world, &attempts, ' ', "").await?;
                                    Val::from(shown_7)
                                });
                                all_6
                            })]),
                        )
                        .await?,
                    &text("\n"),
                )
                .await?;
            } else {
                body = world
                    .call(
                        &json,
                        "dumps",
                        Args::new([{
                            let new_12 = NewDict::default();
                            new_12.put(text("attempts"), attempts.clone());
                            new_12.done()
                        }]),
                    )
                    .await?;
            }
            world
                .call(
                    &marker,
                    "write_text",
                    Args::new([body.clone()]).with("encoding", text("utf-8")),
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
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:recover_if_needed`
fn recover_if_needed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let argv = locals.take("argv");
        let explicit = locals.take("explicit");
        let root = if project_root.is_none() {
            call(
                world,
                "hermes_cli._early_recovery:_project_root",
                Args::default(),
            )
            .await?
        } else {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli._early_recovery:Path",
                        Args::new([project_root.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        };
        if !world.is_true(&explicit).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._early_recovery:_pytest_owns_live_checkout",
                        Args::new([root.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let command_argv = world.look_up("hermes_cli._parser:command_argv").await?;
        let args_ = world
            .call(
                &command_argv,
                "__call__",
                Args::new([if argv.is_none() {
                    item(
                        world,
                        &world.look_up("sys:argv").await?,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    argv.clone()
                }]),
            )
            .await?;
        if !world.is_true(&explicit).await?
            && (equal(
                world,
                &item(
                    world,
                    &args_,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?,
                &list(vec![text("pm")]),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let install_state_dir = world.look_up("pm.environments:install_state_dir").await?;
        let named_install_state_dir = world
            .look_up("pm.environments:named_install_state_dir")
            .await?;
        let refuse_dependency_change = world
            .look_up("pm.environments:refuse_dependency_change")
            .await?;
        if !world
            .call(&named_install_state_dir, "__call__", Args::default())
            .await?
            .is_none()
        {
            if world.is_true(&explicit).await? {
                world
                    .call(&refuse_dependency_change, "__call__", Args::default())
                    .await?;
            }
            return Ok(Val::Bool(false));
        }
        let missing_marker = op(
            world,
            Op::Div,
            &world
                .call(&install_state_dir, "__call__", Args::new([root.clone()]))
                .await?,
            &text(".repair-incomplete"),
        )
        .await?;
        let marker_paths = Val::tuple([
            op(world, Op::Div, &root, &text(".update-incomplete")).await?,
            op(world, Op::Div, &root, &text(".lazy-refresh-incomplete")).await?,
            missing_marker.clone(),
        ]);
        let mut markers = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &marker_paths).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if !(world
                    .is_true(&world.call(&path, "is_file", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(path.clone());
            }
            all_1
        });
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &root, &text("pyproject.toml")).await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
            || !(world.is_true(&explicit).await?
                || world.is_true(&markers).await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_missing_environment",
                            Args::new([root.clone()]),
                        )
                        .await?,
                    )
                    .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._early_recovery:_unadopted_payload_selection",
                            Args::new([root.clone()]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return Ok(Val::Bool(false));
        }
        let lock = call(
            world,
            "hermes_cli._early_recovery:_claim_recovery_lock",
            Args::new([root.clone()]),
        )
        .await?;
        if lock.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut marker = Val::None;
        let mut done_4 = block(async {
markers = list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &marker_paths).await?;
while let Some(thing_7) = each_6.next(world).await? {
let path = thing_7;
if !(world.is_true(&world.call(&path, "is_file", Args::default()).await?).await?) { continue; }
all_5.push(path.clone());
}
all_5 });
if !world.is_true(&markers).await? {
if !world.is_true(&explicit).await? && !(world.is_true(&call(world, "hermes_cli._early_recovery:_missing_environment", Args::new([root.clone()])).await?).await? || world.is_true(&call(world, "hermes_cli._early_recovery:_unadopted_payload_selection", Args::new([root.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&missing_marker, "write_text", Args::new([text("{\"attempts\": 0}")]).with("encoding", text("utf-8"))).await?;
markers = list(vec![missing_marker.clone()]);
}
if { let mut found_8 = false;
let mut each_10 = Each::of(world, &markers).await?;
'search_9: while let Some(thing_11) = each_10.next(world).await? {
let marker_2 = thing_11;
if (world.is_true(&call(world, "hermes_cli._early_recovery:_marker_owner_is_live", Args::new([marker_2.clone()])).await?).await?) {
found_8 = true;
break 'search_9;
}
}
found_8 } {
return Ok(Flow::Return(Val::Bool(false)));
}
if !world.is_true(&explicit).await? && { let mut found_12 = false;
let mut each_14 = Each::of(world, &markers).await?;
'search_13: while let Some(thing_15) = each_14.next(world).await? {
let marker_2 = thing_15;
if (ordered(world, &call(world, "hermes_cli._early_recovery:_read_marker_attempts", Args::new([marker_2.clone()])).await?, &world.look_up("hermes_cli._early_recovery:_EARLY_CORE_INSTALL_MAX_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await?) {
found_12 = true;
break 'search_13;
}
}
found_12 } {
call(world, "builtins:print", Args::new([text("hermes: automatic dependency repair retry limit reached; run `hermes pm repair`")]).with("file", world.look_up("sys:stderr").await?)).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let repair_dependencies = world.look_up("pm.recovery:repair_dependencies").await?;
call(world, "builtins:print", Args::new([text("hermes: repairing the recorded dependency environment...")]).with("file", world.look_up("sys:stderr").await?)).await?;
if world.is_true(&explicit).await? {
world.call(&repair_dependencies, "__call__", Args::new([root.clone()]).with("explicit", Val::Bool(true))).await?;
}
else {
world.call(&repair_dependencies, "__call__", Args::new([root.clone()])).await?;
}
let mut each_16 = Each::of(world, &markers).await?;
while let Some(thing_17) = each_16.next(world).await? {
marker = thing_17;
world.call(&marker, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
}
put_global(world, "hermes_cli._early_recovery", "_UPDATE_RETRY_RECOVERED", Val::Bool(equal(world, &item(world, &args_, &slice(world, Val::None, Val::Int(1), Val::None).await?).await?, &list(vec![text("update")])).await?)).await?;
call(world, "builtins:print", Args::new([text("hermes: dependency environment repaired")]).with("file", world.look_up("sys:stderr").await?)).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_18) = &done_4 {
            let error_18 = error_18.clone();
            if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_18.clone());
                done_4 = block(async {
                    let install_state_permission_message = world
                        .look_up("pm.environments:install_state_permission_message")
                        .await?;
                    if world
                        .is_instance(&exc, &world.name("builtins:PermissionError")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &install_state_permission_message,
                                        "__call__",
                                        Args::new([root.clone(), exc.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        return Err(error_18.clone());
                    }
                    let mut each_19 = Each::of(world, &markers).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        marker = thing_20;
                        call(
                            world,
                            "hermes_cli._early_recovery:_count_failed_attempt",
                            Args::new([marker.clone()]),
                        )
                        .await?;
                    }
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_21 = String::new();
                            shown_21.push_str("hermes: dependency repair failed: ");
                            shown_21 += &shown(world, &exc, ' ', "").await?;
                            shown_21.push_str("; run `hermes pm repair`");
                            Val::from(shown_21)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_22 = block(async {
            call(world, "os:close", Args::new([lock.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_22 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._early_recovery:_claim_recovery_lock`
fn claim_recovery_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let install_state_dir = world.look_up("pm.environments:install_state_dir").await?;
        let lock = world.look_up("hermes_cli.runtime_state:_lock").await?;
        let state = world
            .call(&install_state_dir, "__call__", Args::new([root.clone()]))
            .await?;
        world
            .call(
                &state,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let fd = call(
            world,
            "os:open",
            Args::new([
                op(world, Op::Div, &state, &text(".recovery.lock")).await?,
                op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_CREAT").await?,
                    &world.look_up("os:O_RDWR").await?,
                )
                .await?,
                Val::Int(384),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            if world
                .is_true(
                    &world
                        .call(
                            &lock,
                            "__call__",
                            Args::new([fd.clone()]).with("wait", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(fd.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:close", Args::new([fd.clone()])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli._early_recovery:restore_quarantined_shims",
        restore_quarantined_shims
    ),
    code!("hermes_cli._early_recovery:_project_root", project_root),
    code!(
        "hermes_cli._early_recovery:_read_marker_attempts",
        read_marker_attempts
    ),
    code!("hermes_cli._early_recovery:_process_state", process_state),
    code!("hermes_cli._early_recovery:_pid_is_running", pid_is_running),
    code!(
        "hermes_cli._early_recovery:_marker_owner_is_live",
        marker_owner_is_live
    ),
    code!(
        "hermes_cli._early_recovery:git_operation_in_progress",
        git_operation_in_progress
    ),
    code!("hermes_cli._early_recovery:_git_dir", git_dir),
    code!(
        "hermes_cli._early_recovery:interrupted_pull_marker",
        interrupted_pull_marker
    ),
    code!(
        "hermes_cli._early_recovery:recovery_closure_dir",
        recovery_closure_dir
    ),
    code!("hermes_cli._early_recovery:is_object_id", is_object_id),
    code!("hermes_cli._early_recovery:blob_id", blob_id),
    code!(
        "hermes_cli._early_recovery:recovery_closure_verified",
        recovery_closure_verified
    ),
    code!("hermes_cli._early_recovery:_git_executable", git_executable),
    code!("hermes_cli._early_recovery:_is_git", is_git),
    code!(
        "hermes_cli._early_recovery:_trees_git_could_write",
        trees_git_could_write
    ),
    code!("hermes_cli._early_recovery:_hash_worktree", hash_worktree),
    code!(
        "hermes_cli._early_recovery:_modes_git_wrote",
        modes_git_wrote
    ),
    code!(
        "hermes_cli._early_recovery:_paths_git_wrote",
        paths_git_wrote
    ),
    code!("hermes_cli._early_recovery:_lock_fd", lock_fd),
    code!("hermes_cli._early_recovery:_restore_claim", restore_claim),
    code!("hermes_cli._early_recovery:_git_program", git_program),
    code!("hermes_cli._early_recovery:_git_argv", git_argv),
    code!(
        "hermes_cli._early_recovery:_git_subcommand_of",
        git_subcommand_of
    ),
    code!(
        "hermes_cli._early_recovery:_checkout_places",
        checkout_places
    ),
    code!("hermes_cli._early_recovery:_path_within", path_within),
    code!("hermes_cli._early_recovery:git_works_in", git_works_in),
    code!("hermes_cli._early_recovery:_could_write", could_write),
    code!("hermes_cli._early_recovery:_held_open", held_open),
    code!(
        "hermes_cli._early_recovery:_counts_as_holder",
        counts_as_holder
    ),
    code!("hermes_cli._early_recovery:_exited", exited),
    code!("hermes_cli._early_recovery:_held_open_proc", held_open_proc),
    code!("hermes_cli._early_recovery:_held_open_lsof", held_open_lsof),
    code!("hermes_cli._early_recovery:_lsof_cwds", lsof_cwds),
    code!("hermes_cli._early_recovery:_still_running", still_running),
    code!("hermes_cli._early_recovery:_ps_git_holder", ps_git_holder),
    code!(
        "hermes_cli._early_recovery:_index_lock_holder",
        index_lock_holder
    ),
    code!(
        "hermes_cli._early_recovery:_release_dead_lock",
        release_dead_lock
    ),
    code!(
        "hermes_cli._early_recovery:write_durable_text",
        write_durable_text
    ),
    code!(
        "hermes_cli._early_recovery:restore_interrupted_pull",
        restore_interrupted_pull
    ),
    code!(
        "hermes_cli._early_recovery:_checkout_custody",
        checkout_custody
    ),
    code!(
        "hermes_cli._early_recovery:_claim_owner_alive",
        claim_owner_alive
    ),
    code!(
        "hermes_cli._early_recovery:_resume_killed_rollback",
        resume_killed_rollback
    ),
    code!(
        "hermes_cli._early_recovery:_advise_killed_merge",
        advise_killed_merge
    ),
    code!("hermes_cli._early_recovery:_custody_git", custody_git),
    code!(
        "hermes_cli._early_recovery:_judge_index_lock",
        judge_index_lock
    ),
    code!("hermes_cli._early_recovery:_read_head", read_head),
    code!(
        "hermes_cli._early_recovery:_retire_unattributable",
        retire_unattributable
    ),
    code!(
        "hermes_cli._early_recovery:_restore_holding_claim",
        restore_holding_claim
    ),
    code!(
        "hermes_cli._early_recovery:_put_back_written",
        put_back_written
    ),
    code!("hermes_cli._early_recovery:_lock_identity", lock_identity),
    code!(
        "hermes_cli._early_recovery:_lock_predates_move",
        lock_predates_move
    ),
    code!(
        "hermes_cli._early_recovery:_remember_foreign_lock",
        remember_foreign_lock
    ),
    code!(
        "hermes_cli._early_recovery:_redo_rollback_head",
        redo_rollback_head
    ),
    code!(
        "hermes_cli._early_recovery:_rollback_verified",
        rollback_verified
    ),
    code!("hermes_cli._early_recovery:_put_back_paths", put_back_paths),
    code!("hermes_cli._early_recovery:_keep_aside", keep_aside),
    code!(
        "hermes_cli._early_recovery:relaunch_after_restore",
        relaunch_after_restore
    ),
    code!(
        "hermes_cli._early_recovery:_pytest_owns_live_checkout",
        pytest_owns_live_checkout
    ),
    code!(
        "hermes_cli._early_recovery:_missing_environment",
        missing_environment
    ),
    code!(
        "hermes_cli._early_recovery:_unadopted_payload_selection",
        unadopted_payload_selection
    ),
    code!(
        "hermes_cli._early_recovery:_count_failed_attempt",
        count_failed_attempt
    ),
    code!(
        "hermes_cli._early_recovery:recover_if_needed",
        recover_if_needed
    ),
    code!(
        "hermes_cli._early_recovery:_claim_recovery_lock",
        claim_recovery_lock
    ),
];
