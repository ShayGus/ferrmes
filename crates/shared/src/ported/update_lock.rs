//! `hermes_cli.update_lock` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.update_lock:update_marker_path`
fn update_marker_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut get_default_hermes_root = Val::None;
        let mut done_1 = block(async {
            get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    let home = call(
                        world,
                        "hermes_cli.update_lock:Path",
                        Args::new([{
                            let first_3 =
                                call(world, "os:environ.get", Args::new([text("HERMES_HOME")]))
                                    .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                op(
                                    world,
                                    Op::Div,
                                    &world
                                        .call(
                                            &world.look_up("hermes_cli.update_lock:Path").await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?,
                                    &text(".hermes"),
                                )
                                .await?
                            }
                        }]),
                    )
                    .await?;
                    let root = if equal(
                        world,
                        &world.get(&home, "parent.name").await?,
                        &text("profiles"),
                    )
                    .await?
                    {
                        world.get(&home, "parent.parent").await?
                    } else {
                        home.clone()
                    };
                    return Ok(Flow::Return(
                        op(
                            world,
                            Op::Div,
                            &root,
                            &world.look_up("hermes_cli.update_lock:MARKER_NAME").await?,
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
        op(
            world,
            Op::Div,
            &world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?,
            &world.look_up("hermes_cli.update_lock:MARKER_NAME").await?,
        )
        .await
    })
}

/// `hermes_cli.update_lock:_default_install_root`
fn default_install_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        item(
            world,
            &world
                .get(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.update_lock:Path",
                                Args::new([world
                                    .look_up("hermes_cli.update_lock:__file__")
                                    .await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    "parents",
                )
                .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `hermes_cli.update_lock:_git_common_dir`
fn git_common_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let dot = op(world, Op::Div, &root, &text(".git")).await?;
        let mut gitdir = Val::None;
        let mut done_1 = block(async {
            if world
                .is_true(&world.call(&dot, "is_dir", Args::default()).await?)
                .await?
            {
                gitdir = dot.clone();
            } else if world
                .is_true(&world.call(&dot, "is_file", Args::default()).await?)
                .await?
            {
                let text_ = world
                    .call(
                        &world
                            .call(
                                &dot,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if !(world
                    .is_true(
                        &world
                            .call(&text_, "startswith", Args::new([text("gitdir:")]))
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                gitdir = op(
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
                .await?;
            } else {
                return Ok(Flow::Return(Val::None));
            }
            let common = op(world, Op::Div, &gitdir, &text("commondir")).await?;
            if world
                .is_true(&world.call(&common, "is_file", Args::default()).await?)
                .await?
            {
                gitdir = op(
                    world,
                    Op::Div,
                    &gitdir,
                    &world
                        .call(
                            &world
                                .call(
                                    &common,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        call(
            world,
            "hermes_cli.update_lock:Path",
            Args::new([call(world, "posixpath:normpath", Args::new([gitdir.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_cli.update_lock:checkout_lock_path`
fn checkout_lock_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        let root = call(
            world,
            "hermes_cli.update_lock:Path",
            Args::new([{
                let first_1 = install_root.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.update_lock:_default_install_root",
                        Args::default(),
                    )
                    .await?
                }
            }]),
        )
        .await?;
        let common = call(
            world,
            "hermes_cli.update_lock:_git_common_dir",
            Args::new([root.clone()]),
        )
        .await?;
        Ok(if common.is_none() {
            op(
                world,
                Op::Div,
                &root,
                &world
                    .look_up("hermes_cli.update_lock:CHECKOUT_LOCK_NAME")
                    .await?,
            )
            .await?
        } else {
            op(
                world,
                Op::Div,
                &common,
                &world
                    .look_up("hermes_cli.update_lock:GIT_CHECKOUT_LOCK_NAME")
                    .await?,
            )
            .await?
        })
    })
}

/// `hermes_cli.update_lock:_pid_alive`
fn pid_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let pid_is_running = world
                .look_up("hermes_cli._early_recovery:_pid_is_running")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&pid_is_running, "__call__", Args::new([pid.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not probe pid %s: %s"),
                                pid.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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

/// `hermes_cli.update_lock:_windows_kernel32`
fn windows_kernel32(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = list(vec![
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "BOOL").await?,
            world.get(&wintypes, "DWORD").await?,
        ]);
        world
            .set(
                &world.get(&kernel32, "OpenProcess").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel32, "OpenProcess").await?,
                "restype",
                new_2,
            )
            .await?;
        let new_3 = op(
            world,
            Op::Add,
            &list(vec![world.get(&wintypes, "HANDLE").await?]),
            &op(
                world,
                Op::Mul,
                &list(vec![
                    world
                        .call(
                            &ctypes,
                            "POINTER",
                            Args::new([world.get(&wintypes, "FILETIME").await?]),
                        )
                        .await?,
                ]),
                &Val::Int(4),
            )
            .await?,
        )
        .await?;
        world
            .set(
                &world.get(&kernel32, "GetProcessTimes").await?,
                "argtypes",
                new_3,
            )
            .await?;
        let new_4 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&kernel32, "GetProcessTimes").await?,
                "restype",
                new_4,
            )
            .await?;
        let new_5 = list(vec![world.get(&wintypes, "HANDLE").await?]);
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "argtypes",
                new_5,
            )
            .await?;
        let new_6 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "restype",
                new_6,
            )
            .await?;
        Ok(kernel32.clone())
    })
}

/// `hermes_cli.update_lock:_windows_create_filetime`
fn windows_create_filetime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = call(
            world,
            "hermes_cli.update_lock:_windows_kernel32",
            Args::default(),
        )
        .await?;
        let handle = world
            .call(
                &kernel32,
                "OpenProcess",
                Args::new([Val::Int(4096), Val::Bool(false), pid.clone()]),
            )
            .await?;
        if !world.is_true(&handle).await? {
            return Ok(Val::None);
        }
        let done_1 = block(async {
            let times = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(world, "builtins:range", Args::new([Val::Int(4)])).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let _unused = thing_4;
                    all_2.push(world.call(&wintypes, "FILETIME", Args::default()).await?);
                }
                all_2
            });
            if !(world
                .is_true(
                    &world
                        .call(
                            &kernel32,
                            "GetProcessTimes",
                            Args::new([handle.clone()])
                                .all(
                                    &world
                                        .iterator(&list({
                                            let mut all_5 = Vec::new();
                                            let mut each_6 = Each::of(world, &times).await?;
                                            while let Some(thing_7) = each_6.next(world).await? {
                                                let t = thing_7;
                                                all_5.push(
                                                    world
                                                        .call(
                                                            &ctypes,
                                                            "byref",
                                                            Args::new([t.clone()]),
                                                        )
                                                        .await?,
                                                );
                                            }
                                            all_5
                                        }))
                                        .await?,
                                    world,
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Left,
                        &world
                            .get(&item(world, &times, &Val::Int(0)).await?, "dwHighDateTime")
                            .await?,
                        &Val::Int(32),
                    )
                    .await?,
                    &world
                        .get(&item(world, &times, &Val::Int(0)).await?, "dwLowDateTime")
                        .await?,
                )
                .await?,
            ));
        })
        .await;
        let end_8 = block(async {
            world
                .call(&kernel32, "CloseHandle", Args::new([handle.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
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

/// `hermes_cli.update_lock:_stdlib_create_time`
fn stdlib_create_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                let ticks = call(
                    world,
                    "hermes_cli.update_lock:_windows_create_filetime",
                    Args::new([pid.clone()]),
                )
                .await?;
                return Ok(Flow::Return(if ticks.is_none() {
                    Val::None
                } else {
                    op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Sub,
                            &ticks,
                            &world
                                .look_up("hermes_cli.update_lock:_FILETIME_UNIX_EPOCH")
                                .await?,
                        )
                        .await?,
                        &Val::Float(10000000.0),
                    )
                    .await?
                }));
            }
            if world
                .is_true(&call(world, "posixpath:isdir", Args::new([text("/proc")])).await?)
                .await?
            {
                let mut fh = Val::None;
                let mut stat = Val::None;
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
                    fh = entered_5;
                    stat = world.call(&fh, "read", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_2, done_3).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                let start_ticks = call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &stat,
                                    &slice(
                                        world,
                                        op(
                                            world,
                                            Op::Add,
                                            &world
                                                .call(
                                                    &stat,
                                                    "rindex",
                                                    Args::new([Val::from(vec![41])]),
                                                )
                                                .await?,
                                            &Val::Int(2),
                                        )
                                        .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(19),
                    )
                    .await?]),
                )
                .await?;
                let mut btime = Val::None;
                let scope_6 = call(
                    world,
                    "builtins:open",
                    Args::new([text("/proc/stat"), text("rb")]),
                )
                .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    fh = entered_8;
                    btime = {
                        let mut found_9 = None;
                        let mut each_11 = Each::of(world, &fh).await?;
                        'search_10: while let Some(thing_12) = each_11.next(world).await? {
                            let line = thing_12;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &line,
                                            "startswith",
                                            Args::new([Val::from(vec![
                                                98, 116, 105, 109, 101, 32,
                                            ])]),
                                        )
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            found_9 = Some(
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(
                                        world,
                                        &world.call(&line, "split", Args::default()).await?,
                                        &Val::Int(1),
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                            break 'search_10;
                        }
                        match found_9 {
                            Some(found_9) => found_9,
                            None => {
                                return Err(Error::with_args("builtins:StopIteration", Vec::new()));
                            }
                        }
                    };
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(
                    op(
                        world,
                        Op::Add,
                        &btime,
                        &op(
                            world,
                            Op::Div,
                            &start_ticks,
                            &call(world, "os:sysconf", Args::new([text("SC_CLK_TCK")])).await?,
                        )
                        .await?,
                    )
                    .await?,
                ));
            }
            let out = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "subprocess:run",
                                Args::new([list(vec![
                                    text("ps"),
                                    text("-o"),
                                    text("lstart="),
                                    text("-p"),
                                    call(world, "builtins:str", Args::new([pid.clone()])).await?,
                                ])])
                                .with("capture_output", Val::Bool(true))
                                .with("text", Val::Bool(true))
                                .with("encoding", text("utf-8"))
                                .with("errors", text("replace"))
                                .with("timeout", Val::Int(5))
                                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                                .with("env", {
                                    let new_13 = NewDict::default();
                                    new_13.put(text("PATH"), {
                                        let first_14 = call(
                                            world,
                                            "os:environ.get",
                                            Args::new([text("PATH")]),
                                        )
                                        .await?;
                                        if world.is_true(&first_14).await? {
                                            first_14
                                        } else {
                                            text("/bin:/usr/bin")
                                        }
                                    });
                                    new_13.put(text("LC_ALL"), text("C"));
                                    new_13.put(text("TZ"), text("UTC0"));
                                    new_13.done()
                                })
                                .with("check", Val::Bool(false)),
                            )
                            .await?,
                            "stdout",
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&out).await? {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([call(
                        world,
                        "calendar:timegm",
                        Args::new([call(
                            world,
                            "time:strptime",
                            Args::new([
                                world
                                    .call(
                                        &text(" "),
                                        "join",
                                        Args::new([world
                                            .call(&out, "split", Args::default())
                                            .await?]),
                                    )
                                    .await?,
                                text("%a %b %d %H:%M:%S %Y"),
                            ]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_15) = &done_1 {
            let error_15 = error_15.clone();
            if takes(
                world,
                &error_15,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:StopIteration")?,
                    world.look_up("subprocess:SubprocessError").await?,
                    world.name("builtins:AttributeError")?,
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

/// `hermes_cli.update_lock:process_create_time`
fn process_create_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let target = if pid.is_none() {
            call(world, "os:getpid", Args::default()).await?
        } else {
            pid.clone()
        };
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.update_lock:_stdlib_create_time",
                            Args::new([target.clone()]),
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
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([target.clone()]))
                                .await?,
                            "create_time",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.update_lock:_stdlib_create_time",
                            Args::new([target.clone()]),
                        )
                        .await?,
                    ));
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

/// `hermes_cli.update_lock:_own_create_time`
fn own_create_time(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = call(world, "os:getpid", Args::default()).await?;
        if !equal(
            world,
            &world
                .call(
                    &world.look_up("hermes_cli.update_lock:_OWN_CT").await?,
                    "get",
                    Args::new([text("pid")]),
                )
                .await?,
            &pid,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.update_lock:_OWN_CT").await?,
                    "update",
                    Args::default().with("pid", pid.clone()).with(
                        "ct",
                        call(
                            world,
                            "hermes_cli.update_lock:process_create_time",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?;
        }
        world
            .call(
                &world.look_up("hermes_cli.update_lock:_OWN_CT").await?,
                "get",
                Args::new([text("ct")]),
            )
            .await
    })
}

/// `hermes_cli.update_lock:_as_ct`
fn as_ct(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded = locals.take("recorded");
        if recorded.is_none()
            || world
                .is_instance(
                    &recorded,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
        {
            return Ok(if recorded.is_none() {
                Val::None
            } else {
                call(world, "builtins:float", Args::new([recorded.clone()])).await?
            });
        }
        let match_ = world
            .call(
                &world.look_up("hermes_cli.update_lock:_CT_VALUE").await?,
                "fullmatch",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([recorded.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "removeprefix",
                        Args::new([text("ct:")]),
                    )
                    .await?]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            call(
                world,
                "builtins:float",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(0)]))
                    .await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_lock:incarnation_live`
fn incarnation_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pid = locals.take("pid");
        let recorded_ct = locals.take("recorded_ct");
        let mut done_1 = block(async {
            pid = call(world, "builtins:int", Args::new([pid.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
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
        call(
            world,
            "hermes_cli.update_lock:_incarnation",
            Args::new([
                pid.clone(),
                call(
                    world,
                    "hermes_cli.update_lock:_as_ct",
                    Args::new([recorded_ct.clone()]),
                )
                .await?,
                call(world, "hermes_cli.update_lock:_real_world", Args::default()).await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.update_lock:_real_world`
fn real_world(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.update_lock:_World",
            Args::new([
                call(world, "os:getpid", Args::default()).await?,
                call(
                    world,
                    "hermes_cli.update_lock:_own_create_time",
                    Args::default(),
                )
                .await?,
                call(world, "time:time", Args::default()).await?,
                world.look_up("hermes_cli.update_lock:_pid_alive").await?,
                world
                    .look_up("hermes_cli.update_lock:process_create_time")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.update_lock:_incarnation`
fn incarnation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let recorded = locals.take("recorded");
        let w = locals.take("w");
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        if equal(world, &pid, &world.get(&w, "pid").await?).await? {
            if world.get(&w, "ct").await?.is_none() {
                return Ok(Val::Bool(recorded.is_none()));
            }
            if recorded.is_none() {
                return Ok(Val::Bool(false));
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:abs",
                    Args::new([op(world, Op::Sub, &world.get(&w, "ct").await?, &recorded).await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.update_lock:_OWN_CREATE_TIME_EPSILON")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
            return Ok({
                let first_4 = world.call(&recorded, "is_integer", Args::default()).await?;
                if world.is_true(&first_4).await? {
                    Val::Bool('compare: {
                        let side_3 = Val::Int(0);
                        let side_1 =
                            op(world, Op::Sub, &world.get(&w, "ct").await?, &recorded).await?;
                        if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_2 = world
                            .look_up("hermes_cli.update_lock:_WHOLE_SECOND_CT")
                            .await?;
                        if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                            break 'compare false;
                        }
                        true
                    })
                } else {
                    first_4
                }
            });
        }
        if !(world
            .is_true(&world.call(&w, "alive", Args::new([pid.clone()])).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let actual = if recorded.is_none() {
            Val::None
        } else {
            world.call(&w, "ct_of", Args::new([pid.clone()])).await?
        };
        Ok(if recorded.is_none() || actual.is_none() {
            Val::None
        } else {
            Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([op(world, Op::Sub, &actual, &recorded).await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.update_lock:CREATE_TIME_TOLERANCE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?,
            )
        })
    })
}

/// `hermes_cli.update_lock:_identity_live`
fn identity_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let age = locals.take("age");
        let world_ = locals.take("world");
        let verdict = call(
            world,
            "hermes_cli.update_lock:_incarnation",
            Args::new([pid.clone(), create_time.clone(), {
                let first_1 = world_.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "hermes_cli.update_lock:_real_world", Args::default()).await?
                }
            }]),
        )
        .await?;
        Ok(if verdict.is_none() {
            Val::Bool(
                ordered(
                    world,
                    &age,
                    &world
                        .look_up("hermes_cli.update_lock:UPDATE_MARKER_MAX_AGE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?,
            )
        } else {
            verdict.clone()
        })
    })
}

/// `hermes_cli.update_lock:_identity_line`
fn identity_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let ct = call(
            world,
            "hermes_cli.update_lock:process_create_time",
            Args::new([pid.clone()]),
        )
        .await?;
        Ok(if ct.is_none() {
            text("")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("ct:");
                shown_1 += &shown(world, &ct, ' ', ".3f").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `hermes_cli.update_lock:_handoff_pid`
fn handoff_pid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([
                                world
                                    .look_up("hermes_cli.update_lock:HANDOFF_PID_ENV")
                                    .await?,
                                text(""),
                            ]),
                        )
                        .await?,
                        "strip",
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
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                pid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.update_lock:_windows_parent_pid`
fn windows_parent_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let ctypes = world.look_up("ctypes").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.update_lock:_windows_toolhelp_api",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let kernel32 = part_1;
        let processentry32w = part_2;
        let snapshot = world
            .call(
                &kernel32,
                "CreateToolhelp32Snapshot",
                Args::new([Val::Int(2), Val::Int(0)]),
            )
            .await?;
        if !world.is_true(&snapshot).await?
            || (equal(
                world,
                &snapshot,
                &world
                    .get(
                        &world
                            .call(&ctypes, "c_void_p", Args::new([Val::Int(-1)]))
                            .await?,
                        "value",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut parent = Val::None;
        let done_3 = block(async {
            let entry = world
                .call(&processentry32w, "__call__", Args::default())
                .await?;
            world
                .set(
                    &entry,
                    "dwSize",
                    world
                        .call(&ctypes, "sizeof", Args::new([processentry32w.clone()]))
                        .await?,
                )
                .await?;
            let mut found = world
                .call(
                    &kernel32,
                    "Process32FirstW",
                    Args::new([
                        snapshot.clone(),
                        world
                            .call(&ctypes, "byref", Args::new([entry.clone()]))
                            .await?,
                    ]),
                )
                .await?;
            while world.is_true(&found).await? {
                if equal(world, &world.get(&entry, "th32ProcessID").await?, &pid).await? {
                    parent = call(
                        world,
                        "builtins:int",
                        Args::new([world.get(&entry, "th32ParentProcessID").await?]),
                    )
                    .await?;
                    break;
                }
                found = world
                    .call(
                        &kernel32,
                        "Process32NextW",
                        Args::new([
                            snapshot.clone(),
                            world
                                .call(&ctypes, "byref", Args::new([entry.clone()]))
                                .await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        let end_4 = block(async {
            world
                .call(&kernel32, "CloseHandle", Args::new([snapshot.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&parent).await? {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.update_lock:_windows_create_filetime",
                    Args::new([parent.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.update_lock:_windows_create_filetime",
                    Args::new([pid.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let parent_created = part_5;
        let child_created = part_6;
        if !parent_created.is_none()
            && !child_created.is_none()
            && (ordered(
                world,
                &parent_created,
                &child_created,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(parent.clone())
    })
}

/// `hermes_cli.update_lock:_stdlib_parent_pid`
fn stdlib_parent_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.update_lock:_windows_parent_pid",
                        Args::new([pid.clone()]),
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
                        world.name("builtins:AttributeError")?,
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
        }
        let mut stat = Val::None;
        let mut done_3 = block(async {
            if world
                .is_true(&call(world, "posixpath:isdir", Args::new([text("/proc")])).await?)
                .await?
            {
                let scope_4 = call(
                    world,
                    "builtins:open",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("/proc/");
                            shown_6 += &shown(world, &pid, ' ', "").await?;
                            shown_6.push_str("/stat");
                            Val::from(shown_6)
                        },
                        text("rb"),
                    ]),
                )
                .await?;
                let entered_7 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    let fh = entered_7;
                    stat = world.call(&fh, "read", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            } else {
                let out = world
                    .get(
                        &call(
                            world,
                            "subprocess:run",
                            Args::new([list(vec![
                                text("ps"),
                                text("-o"),
                                text("ppid="),
                                text("-p"),
                                call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            ])])
                            .with("capture_output", Val::Bool(true))
                            .with("text", Val::Bool(true))
                            .with("encoding", text("utf-8"))
                            .with("errors", text("replace"))
                            .with("check", Val::Bool(true))
                            .with("timeout", Val::Int(5))
                            .with("stdin", world.look_up("subprocess:DEVNULL").await?),
                        )
                        .await?,
                        "stdout",
                    )
                    .await?;
                let value = call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_8 = world.call(&out, "strip", Args::default()).await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            Val::Int(-1)
                        }
                    }]),
                )
                .await?;
                return Ok(Flow::Return(
                    if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                        value.clone()
                    } else {
                        Val::None
                    },
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_10 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &stat,
                                    &slice(
                                        world,
                                        op(
                                            world,
                                            Op::Add,
                                            &world
                                                .call(
                                                    &stat,
                                                    "rindex",
                                                    Args::new([Val::from(vec![41])]),
                                                )
                                                .await?,
                                            &Val::Int(2),
                                        )
                                        .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_10 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_is_ancestor_pid`
fn is_ancestor_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &pid,
            &call(world, "os:getppid", Args::default()).await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut _unused = Val::None;
        let mut parent = Val::None;
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let mut proc = world.call(&psutil, "Process", Args::default()).await?;
            let seen = set(world, vec![world.get(&proc, "pid").await?]).await?;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .look_up("hermes_cli.update_lock:_MAX_ANCESTRY_DEPTH")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                _unused = thing_3;
                parent = world.call(&proc, "parent", Args::default()).await?;
                if parent.is_none() {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                if equal(world, &world.get(&parent, "pid").await?, &pid).await? {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                if contains(world, &seen, &world.get(&parent, "pid").await?).await? {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world
                    .call(&seen, "add", Args::new([world.get(&parent, "pid").await?]))
                    .await?;
                proc = parent.clone();
            }
            world
                .call(
                    &world.look_up("hermes_cli.update_lock:logger").await?,
                    "debug",
                    Args::new([
                        text("Gave up walking process ancestry for pid %s after %s links"),
                        pid.clone(),
                        world
                            .look_up("hermes_cli.update_lock:_MAX_ANCESTRY_DEPTH")
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(false)));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    let mut child = call(world, "os:getpid", Args::default()).await?;
                    let mut each_5 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([Val::Int(32)])).await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        _unused = thing_6;
                        parent = call(
                            world,
                            "hermes_cli.update_lock:_stdlib_parent_pid",
                            Args::new([child.clone()]),
                        )
                        .await?;
                        if parent.is_none() {
                            return Ok(Flow::Return(Val::Bool(false)));
                        }
                        if equal(world, &parent, &pid).await? {
                            return Ok(Flow::Return(Val::Bool(true)));
                        }
                        if equal(world, &parent, &child).await? {
                            return Ok(Flow::Return(Val::Bool(false)));
                        }
                        child = parent.clone();
                    }
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not walk process ancestry for pid %s: %s"),
                                pid.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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

/// `hermes_cli.update_lock:_is_runtime_host`
fn is_runtime_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmdline = locals.take("cmdline");
        let looks_like_gateway_command_line = world
            .look_up("gateway.status:looks_like_gateway_command_line")
            .await?;
        let hermes_holder_subcommand = world
            .look_up("hermes_cli.update_cmd_windows:_hermes_holder_subcommand")
            .await?;
        let line = world
            .call(&text(" "), "join", Args::new([cmdline.clone()]))
            .await?;
        Ok({
            let first_1 = world
                .call(
                    &looks_like_gateway_command_line,
                    "__call__",
                    Args::new([line.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    contains(
                        world,
                        &Val::tuple([text("serve"), text("dashboard")]),
                        &world
                            .call(
                                &hermes_holder_subcommand,
                                "__call__",
                                Args::new([line.clone()]),
                            )
                            .await?,
                    )
                    .await?,
                )
            }
        })
    })
}

/// `hermes_cli.update_lock:_runtime_host_below`
fn runtime_host_below(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder_pid = locals.take("holder_pid");
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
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
            let mut proc = world
                .call(
                    &world.call(&psutil, "Process", Args::default()).await?,
                    "parent",
                    Args::default(),
                )
                .await?;
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .look_up("hermes_cli.update_lock:_MAX_ANCESTRY_DEPTH")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let _unused = thing_5;
                if proc.is_none()
                    || (equal(world, &world.get(&proc, "pid").await?, &holder_pid).await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                let scope_6 = call(
                    world,
                    "hermes_cli.update_lock:suppress",
                    Args::new([world.get(&psutil, "Error").await?]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_is_runtime_host",
                                Args::new([world.call(&proc, "cmdline", Args::default()).await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                proc = world.call(&proc, "parent", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.get(&psutil, "Error").await?).await? {
                done_3 = block(async {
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
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.update_lock:_Marker.base`
fn marker_base(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &Val::from(Vec::new()),
                "join",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &world.get(&this, "raw").await?,
                            "splitlines",
                            Args::default().with("keepends", Val::Bool(true)),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(3), Val::None).await?,
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.update_lock:_Marker.run`
fn marker_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.is_true(&world.get(&this, "runs").await?).await? {
            item(world, &world.get(&this, "runs").await?, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_lock:_Marker.age`
fn marker_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let world_ = locals.take("world");
        let now = if world_.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            world.get(&world_, "now").await?
        };
        Ok(if !world.get(&this, "started_at").await?.is_none() {
            op(world, Op::Sub, &now, &world.get(&this, "started_at").await?).await?
        } else {
            call(world, "builtins:float", Args::new([text("inf")])).await?
        })
    })
}

/// `hermes_cli.update_lock:_Marker.owner_live`
fn marker_owner_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let world_ = locals.take("world");
        Ok({
            let first_1 = Val::Bool(!world.get(&this, "started_at").await?.is_none());
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.update_lock:_identity_live",
                    Args::new([
                        world.get(&this, "pid").await?,
                        world.get(&this, "create_time").await?,
                        world
                            .call(&this, "age", Args::new([world_.clone()]))
                            .await?,
                        world_.clone(),
                    ]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.update_lock:_Marker.delegate_live`
fn marker_delegate_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let world_ = locals.take("world");
        Ok({
            let first_2 = Val::Bool(!world.get(&this, "delegate_pid").await?.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(!world.get(&this, "started_at").await?.is_none());
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.update_lock:_identity_live",
                            Args::new([
                                world.get(&this, "delegate_pid").await?,
                                world.get(&this, "delegate_create_time").await?,
                                world
                                    .call(&this, "age", Args::new([world_.clone()]))
                                    .await?,
                                world_.clone(),
                            ]),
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

/// `hermes_cli.update_lock:_Marker.live_pid`
fn marker_live_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let world_ = locals.take("world");
        if world.is_true(&world.get(&this, "in_flight").await?).await? {
            return Ok(Val::Int(0));
        }
        if world
            .is_true(
                &world
                    .call(&this, "owner_live", Args::new([world_.clone()]))
                    .await?,
            )
            .await?
        {
            return world.get(&this, "pid").await;
        }
        Ok(
            if world
                .is_true(
                    &world
                        .call(&this, "delegate_live", Args::new([world_.clone()]))
                        .await?,
                )
                .await?
            {
                world.get(&this, "delegate_pid").await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.update_lock:_Marker.canonical`
fn marker_canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pid = locals.take("pid");
        let ct_text = locals.take("ct_text");
        let body = op(
            world,
            Op::Add,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &pid, ' ', "").await?;
                shown_1.push_str("\n");
                shown_1 += &shown(world, &world.get(&this, "started_at").await?, ' ', "").await?;
                shown_1.push_str("\n");
                Val::from(shown_1)
            },
            &if world.is_true(&ct_text).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("ct:");
                    shown_2 += &shown(world, &ct_text, ' ', "").await?;
                    shown_2.push_str("\n");
                    Val::from(shown_2)
                }
            } else {
                text("")
            },
        )
        .await?;
        world
            .call(
                &op(
                    world,
                    Op::Add,
                    &body,
                    &world
                        .call(
                            &text(""),
                            "join",
                            Args::new([list({
                                let mut all_3 = Vec::new();
                                let mut each_4 =
                                    Each::of(world, &world.get(&this, "runs").await?).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let run = thing_5;
                                    all_3.push({
                                        let mut shown_6 = String::new();
                                        shown_6.push_str("run:");
                                        shown_6 += &shown(world, &run, ' ', "").await?;
                                        shown_6.push_str("\n");
                                        Val::from(shown_6)
                                    });
                                }
                                all_3
                            })]),
                        )
                        .await?,
                )
                .await?,
                "encode",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.update_lock:_bounded_int`
fn bounded_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.update_lock:_INT_LINE").await?,
                        "fullmatch",
                        Args::new([text_.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let significant = {
            let first_1 = world.call(&text_, "lstrip", Args::new([text("0")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("0")
            }
        };
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([significant.clone()])).await?,
            &call(
                world,
                "builtins:len",
                Args::new([call(world, "builtins:str", Args::new([limit.clone()])).await?]),
            )
            .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let value = call(world, "builtins:int", Args::new([significant.clone()])).await?;
        Ok(
            if ordered(world, &value, &limit, std::cmp::Ordering::is_le).await? {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.update_lock:_parse_marker`
fn parse_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mtime = locals.take("mtime");
        let text_ = world
            .call(
                &world
                    .call(
                        &raw,
                        "decode",
                        Args::new([text("utf-8")]).with("errors", text("replace")),
                    )
                    .await?,
                "removeprefix",
                Args::new([text("\u{feff}")]),
            )
            .await?;
        let mut lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&text_, "split", Args::new([text("\n")])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                all_1.push(
                    world
                        .call(
                            &world
                                .call(&line, "removesuffix", Args::new([text("\r")]))
                                .await?,
                            "strip",
                            Args::new([text(" \t")]),
                        )
                        .await?,
                );
            }
            all_1
        });
        lines = change(
            world,
            Op::Add,
            &lines,
            &op(
                world,
                Op::Mul,
                &list(vec![text("")]),
                &op(
                    world,
                    Op::Sub,
                    &Val::Int(3),
                    &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                )
                .await?,
            )
            .await?,
        )
        .await?;
        let mut pid = call(
            world,
            "hermes_cli.update_lock:_bounded_int",
            Args::new([
                item(world, &lines, &Val::Int(0)).await?,
                world.look_up("hermes_cli.update_lock:_U32_MAX").await?,
            ]),
        )
        .await?;
        let started_at = if !pid.is_none() {
            call(
                world,
                "hermes_cli.update_lock:_bounded_int",
                Args::new([
                    item(world, &lines, &Val::Int(1)).await?,
                    world.look_up("hermes_cli.update_lock:_U64_MAX").await?,
                ]),
            )
            .await?
        } else {
            Val::None
        };
        pid = if pid.is_none() {
            Val::Int(-1)
        } else {
            pid.clone()
        };
        let ct = world
            .call(
                &world.look_up("hermes_cli.update_lock:_CT_LINE").await?,
                "fullmatch",
                Args::new([item(world, &lines, &Val::Int(2)).await?]),
            )
            .await?;
        let delegates = world
            .iterator(&list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world
                                .get(
                                    &world
                                        .look_up("hermes_cli.update_lock:_DELEGATE_LINE")
                                        .await?,
                                    "fullmatch",
                                )
                                .await?,
                            item(
                                world,
                                &lines,
                                &slice(world, Val::Int(3), Val::None, Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let m = thing_6;
                    if !world.is_true(&m).await? {
                        continue;
                    }
                    all_4.push(Val::tuple([
                        m.clone(),
                        call(
                            world,
                            "hermes_cli.update_lock:_bounded_int",
                            Args::new([
                                world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                world.look_up("hermes_cli.update_lock:_U32_MAX").await?,
                            ]),
                        )
                        .await?,
                    ]));
                }
                all_4
            }))
            .await?;
        let [part_13, part_14] = unpack(world, &{
            let mut found_7 = None;
            let mut each_9 = Each::of(world, &delegates).await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let m = part_11;
                let d = part_12;
                if !!d.is_none() {
                    continue;
                }
                found_7 = Some(Val::tuple([m.clone(), d.clone()]));
                break 'search_8;
            }
            match found_7 {
                Some(found_7) => found_7,
                None => Val::tuple([Val::None, Val::None]),
            }
        })
        .await?;
        let delegate = part_13;
        let delegate_pid = part_14;
        let runs = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world
                                .get(
                                    &world.look_up("hermes_cli.update_lock:_RUN_LINE").await?,
                                    "fullmatch",
                                )
                                .await?,
                            item(
                                world,
                                &lines,
                                &slice(world, Val::Int(3), Val::None, Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let m = thing_17;
                    if !world.is_true(&m).await? {
                        continue;
                    }
                    all_15.push(world.call(&m, "group", Args::new([Val::Int(1)])).await?);
                }
                all_15
            })]),
        )
        .await?;
        let in_flight = Val::Bool(
            !world.is_true(&raw).await?
                && !mtime.is_none()
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:time", Args::default()).await?,
                        &mtime,
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.update_lock:EMPTY_MARKER_GRACE_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        );
        call(
            world,
            "hermes_cli.update_lock:_Marker",
            Args::default()
                .with("raw", raw.clone())
                .with("pid", pid.clone())
                .with("started_at", started_at.clone())
                .with(
                    "create_time",
                    if world.is_true(&ct).await? {
                        call(
                            world,
                            "builtins:float",
                            Args::new([world.call(&ct, "group", Args::new([Val::Int(1)])).await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                )
                .with("delegate_pid", delegate_pid.clone())
                .with(
                    "delegate_create_time",
                    if world.is_true(&delegate).await? {
                        call(
                            world,
                            "builtins:float",
                            Args::new([world
                                .call(&delegate, "group", Args::new([Val::Int(2)]))
                                .await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                )
                .with("in_flight", in_flight.clone())
                .with(
                    "ct_text",
                    if world.is_true(&ct).await? {
                        world.call(&ct, "group", Args::new([Val::Int(1)])).await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "delegate_ct_text",
                    if world.is_true(&delegate).await? {
                        world
                            .call(&delegate, "group", Args::new([Val::Int(2)]))
                            .await?
                    } else {
                        Val::None
                    },
                )
                .with("runs", runs.clone()),
        )
        .await
    })
}

/// `hermes_cli.update_lock:judge_marker`
fn judge_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let world_ = locals.take("world");
        let w = {
            let first_1 = world_.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.update_lock:_real_world", Args::default()).await?
            }
        };
        let marker = call(
            world,
            "hermes_cli.update_lock:_parse_marker",
            Args::new([raw.clone()]),
        )
        .await?;
        if world.get(&marker, "started_at").await?.is_none() {
            return Ok(Val::tuple([text("malformed"), Val::None, Val::None]));
        }
        let owner = world
            .call(&marker, "live_pid", Args::new([w.clone()]))
            .await?;
        if owner.is_none() {
            return Ok(Val::tuple([
                text("dead"),
                Val::None,
                world.get(&marker, "run").await?,
            ]));
        }
        let ours = {
            let first_3 = {
                let first_4 = Val::Bool(
                    equal(
                        world,
                        &world.get(&marker, "pid").await?,
                        &world.get(&w, "pid").await?,
                    )
                    .await?,
                );
                if world.is_true(&first_4).await? {
                    world
                        .call(&marker, "owner_live", Args::new([w.clone()]))
                        .await?
                } else {
                    first_4
                }
            };
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(
                        equal(
                            world,
                            &world.get(&marker, "delegate_pid").await?,
                            &world.get(&w, "pid").await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        world
                            .call(&marker, "delegate_live", Args::new([w.clone()]))
                            .await?
                    } else {
                        first_2
                    }
                }
            }
        };
        Ok(Val::tuple([
            if world.is_true(&ours).await? {
                text("ours")
            } else {
                text("live")
            },
            owner.clone(),
            world.get(&marker, "run").await?,
        ]))
    })
}

/// `hermes_cli.update_lock:_release_decision`
fn release_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let world_ = locals.take("world");
        let w = {
            let first_1 = world_.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.update_lock:_real_world", Args::default()).await?
            }
        };
        let marker = call(
            world,
            "hermes_cli.update_lock:_parse_marker",
            Args::new([raw.clone()]),
        )
        .await?;
        if world.get(&marker, "started_at").await?.is_none() {
            return Ok(Val::tuple([text("keep"), Val::None]));
        }
        if (equal(
            world,
            &world.get(&marker, "pid").await?,
            &world.get(&w, "pid").await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&marker, "owner_live", Args::new([w.clone()]))
                        .await?,
                )
                .await?
        {
            if (!contains(
                world,
                &Val::tuple([Val::None, world.get(&w, "pid").await?]),
                &world.get(&marker, "delegate_pid").await?,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(&marker, "delegate_live", Args::new([w.clone()]))
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::tuple([
                    text("rewrite"),
                    world
                        .call(
                            &marker,
                            "canonical",
                            Args::new([
                                world.get(&marker, "delegate_pid").await?,
                                world.get(&marker, "delegate_ct_text").await?,
                            ]),
                        )
                        .await?,
                ]));
            }
            return Ok(Val::tuple([text("delete"), Val::None]));
        }
        if (equal(
            world,
            &world.get(&marker, "delegate_pid").await?,
            &world.get(&w, "pid").await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&marker, "delegate_live", Args::new([w.clone()]))
                        .await?,
                )
                .await?
        {
            if world
                .is_true(
                    &world
                        .call(&marker, "owner_live", Args::new([w.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Val::tuple([
                    text("rewrite"),
                    world
                        .call(
                            &marker,
                            "canonical",
                            Args::new([
                                world.get(&marker, "pid").await?,
                                world.get(&marker, "ct_text").await?,
                            ]),
                        )
                        .await?,
                ]));
            }
            return Ok(Val::tuple([text("delete"), Val::None]));
        }
        Ok(Val::tuple([text("keep"), Val::None]))
    })
}

/// `hermes_cli.update_lock:_read_bytes`
fn read_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&path, "read_bytes", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.update_lock:_read_marker`
fn read_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let raw = call(
            world,
            "hermes_cli.update_lock:_read_bytes",
            Args::new([path.clone()]),
        )
        .await?;
        if raw.is_none() {
            return Ok(Val::None);
        }
        let mut mtime = Val::None;
        if !world.is_true(&raw).await? {
            let scope_1 = call(
                world,
                "hermes_cli.update_lock:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                mtime = world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mtime",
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
        }
        call(
            world,
            "hermes_cli.update_lock:_parse_marker",
            Args::new([raw.clone()]).with("mtime", mtime.clone()),
        )
        .await
    })
}

/// `hermes_cli.update_lock:_tmp_sibling`
fn tmp_sibling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                    shown_1.push_str(".");
                    shown_1 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".");
                    shown_1 += &shown(
                        world,
                        &call(world, "secrets:token_hex", Args::new([Val::Int(4)])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".tmp");
                    Val::from(shown_1)
                }]),
            )
            .await
    })
}

/// `hermes_cli.update_lock:_tmp_writer_gone`
fn tmp_writer_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let entry = locals.take("entry");
        if owner.is_none() {
            return Ok(Val::Bool(true));
        }
        if !equal(
            world,
            &owner,
            &call(world, "os:getpid", Args::default()).await?,
        )
        .await?
        {
            return Ok(Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_lock:_pid_alive",
                            Args::new([owner.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            ));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &world
                        .get(
                            &world.call(&entry, "stat", Args::default()).await?,
                            "st_mtime",
                        )
                        .await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.update_lock:OWN_PID_TMP_STALE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.update_lock:_sweep_dead_tmp_siblings`
fn sweep_dead_tmp_siblings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let prefix = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
            shown_1.push_str(".");
            Val::from(shown_1)
        };
        let scope_2 = call(
            world,
            "hermes_cli.update_lock:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&path, "parent").await?,
                        "iterdir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let entry = thing_5;
                let name = world.get(&entry, "name").await?;
                let owner = item(
                    world,
                    &world
                        .call(
                            &item(
                                world,
                                &name,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([prefix.clone()]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "split",
                            Args::new([text("."), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?;
                if !(world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([prefix.clone()]))
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&name, "endswith", Args::new([text(".tmp")]))
                                .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.update_lock:_INT_LINE").await?,
                                    "fullmatch",
                                    Args::new([owner.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                let scope_6 = call(
                    world,
                    "hermes_cli.update_lock:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_tmp_writer_gone",
                                Args::new([
                                    call(
                                        world,
                                        "hermes_cli.update_lock:_bounded_int",
                                        Args::new([
                                            owner.clone(),
                                            world
                                                .look_up("hermes_cli.update_lock:_U32_MAX")
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                    entry.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world.call(&entry, "unlink", Args::default()).await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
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

/// `hermes_cli.update_lock:marker_mutex_path`
fn marker_mutex_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &path,
                "with_name",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.get(&path, "name").await?,
                    &world.look_up("hermes_cli.update_lock:MUTEX_SUFFIX").await?,
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.update_lock:_windows_open_exclusive`
fn windows_open_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "HANDLE").await?,
        ]);
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "restype",
                new_2,
            )
            .await?;
        let invalid = world
            .get(
                &world
                    .call(&ctypes, "c_void_p", Args::new([Val::Int(-1)]))
                    .await?,
                "value",
            )
            .await?;
        let mut error = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([Val::Int(3_221_225_472), Val::Int(4)]),
                Val::tuple([Val::Int(2_147_483_648), Val::Int(3)]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let access = part_5;
            let disposition = part_6;
            let handle = world
                .call(
                    &kernel32,
                    "CreateFileW",
                    Args::new([
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                        access.clone(),
                        Val::Int(0),
                        Val::None,
                        disposition.clone(),
                        Val::Int(128),
                        Val::None,
                    ]),
                )
                .await?;
            if world.is_true(&handle).await? && (!equal(world, &handle, &invalid).await?) {
                return Ok(handle.clone());
            }
            error = world
                .call(&ctypes, "get_last_error", Args::default())
                .await?;
            if equal(world, &error, &Val::Int(32)).await? {
                return Ok(Val::None);
            }
            if !equal(world, &error, &Val::Int(5)).await? {
                break;
            }
        }
        return Err(raised(
            world,
            &world
                .call(&ctypes, "WinError", Args::new([error.clone()]))
                .await?,
        )
        .await);
    })
}

/// `hermes_cli.update_lock:_windows_close`
fn windows_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let ctypes = world.look_up("ctypes").await?;
        world
            .call(
                &world
                    .call(&ctypes, "WinDLL", Args::new([text("kernel32")]))
                    .await?,
                "CloseHandle",
                Args::new([handle.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_mutex_acquire`
fn mutex_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let wait = locals.take("wait");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &wait,
        )
        .await?;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            loop {
                let handle = call(
                    world,
                    "hermes_cli.update_lock:_windows_open_exclusive",
                    Args::new([path.clone()]),
                )
                .await?;
                if !handle.is_none() {
                    return Ok(handle.clone());
                }
                if ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.update_lock:MarkerBusy",
                            Args::new([{
                                let mut shown_1 = String::new();
                                shown_1 += &shown(world, &path, ' ', "").await?;
                                shown_1.push_str(" is held by another update");
                                Val::from(shown_1)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                call(world, "time:sleep", Args::new([Val::Float(0.02)])).await?;
            }
        }
        let fcntl = world.look_up("fcntl").await?;
        let mut fd = Val::None;
        let mut done_2 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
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
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:PermissionError")?).await? {
                done_2 = block(async {
                    fd = call(
                        world,
                        "os:open",
                        Args::new([path.clone(), world.look_up("os:O_RDONLY").await?]),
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
        let mut done_4 = block(async {
            loop {
                let mut done_5 = block(async {
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([
                                fd.clone(),
                                op(
                                    world,
                                    Op::Or,
                                    &world.get(&fcntl, "LOCK_EX").await?,
                                    &world.get(&fcntl, "LOCK_NB").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(fd.clone()));
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:BlockingIOError")?).await? {
                        done_5 = block(async {
                            if ordered(
                                world,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &deadline,
                                std::cmp::Ordering::is_ge,
                            )
                            .await?
                            {
                                return Err(raised_from(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.update_lock:MarkerBusy",
                                        Args::new([{
                                            let mut shown_7 = String::new();
                                            shown_7 += &shown(world, &path, ' ', "").await?;
                                            shown_7.push_str(" is held by another update");
                                            Val::from(shown_7)
                                        }]),
                                    )
                                    .await?,
                                    &Val::None,
                                )
                                .await);
                            }
                            call(world, "time:sleep", Args::new([Val::Float(0.02)])).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break | Flow::Continue => continue,
                }
            }
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_4 = block(async {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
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

/// `hermes_cli.update_lock:marker_mutex`
fn marker_mutex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let wait = locals.take("wait");
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "hermes_cli.update_lock:marker_mutex_path",
                Args::new([path.clone()]),
            )
            .await?]),
        )
        .await?;
        let mut held = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("hermes_cli.update_lock:_MUTEX_HELD").await?,
                text("keys"),
                Val::None,
            ]),
        )
        .await?;
        if held.is_none() {
            let value_1 = NewDict::default().done();
            held = value_1.clone();
            let new_2 = value_1.clone();
            world
                .set(
                    &world.look_up("hermes_cli.update_lock:_MUTEX_HELD").await?,
                    "keys",
                    new_2,
                )
                .await?;
        }
        if world
            .is_true(&world.call(&held, "get", Args::new([key.clone()])).await?)
            .await?
        {
            let own_3 = held.clone();
            let index_4 = key.clone();
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            let done_5 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_6 = block(async {
                let own_7 = held.clone();
                let index_8 = key.clone();
                let new = change(
                    world,
                    Op::Sub,
                    &item(world, &own_7, &index_8).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_7, &index_8, new).await?;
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
            return Ok(Val::None);
        }
        let handle = call(
            world,
            "hermes_cli.update_lock:_mutex_acquire",
            Args::new([
                call(
                    world,
                    "hermes_cli.update_lock:Path",
                    Args::new([key.clone()]),
                )
                .await?,
                wait.clone(),
            ]),
        )
        .await?;
        put_item(world, &held, &key, Val::Int(1)).await?;
        let done_9 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_10 = block(async {
            world
                .call(&held, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                call(
                    world,
                    "hermes_cli.update_lock:_windows_close",
                    Args::new([handle.clone()]),
                )
                .await?;
            } else {
                call(world, "os:close", Args::new([handle.clone()])).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_compare_and_swap`
fn compare_and_swap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let expected = locals.take("expected");
        let new = locals.take("new");
        let scope_1 = call(
            world,
            "hermes_cli.update_lock:marker_mutex",
            Args::new([path.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "hermes_cli.update_lock:_read_bytes",
                    Args::new([path.clone()]),
                )
                .await?,
                &expected,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let tmp = call(
                world,
                "hermes_cli.update_lock:_tmp_sibling",
                Args::new([path.clone()]),
            )
            .await?;
            let mut done_3 = block(async {
                let scope_4 =
                    call(world, "builtins:open", Args::new([tmp.clone(), text("wb")])).await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    let fh = entered_6;
                    world.call(&fh, "write", Args::new([new.clone()])).await?;
                    world.call(&fh, "flush", Args::default()).await?;
                    call(
                        world,
                        "os:fsync",
                        Args::new([world.call(&fh, "fileno", Args::default()).await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                call(world, "os:replace", Args::new([tmp.clone(), path.clone()])).await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_7.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.update_lock:logger").await?,
                                "debug",
                                Args::new([
                                    text("Could not rewrite update marker %s: %s"),
                                    path.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            let end_8 = block(async {
                let scope_9 = call(
                    world,
                    "hermes_cli.update_lock:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_9).await?;
                let done_10 = block(async {
                    world.call(&tmp, "unlink", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_9, done_10).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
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

/// `hermes_cli.update_lock:_live_partners`
fn live_partners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        if world
            .is_true(&world.get(&marker, "in_flight").await?)
            .await?
        {
            return Ok(list(vec![Val::Int(0)]));
        }
        let partners = list(vec![]);
        if world
            .is_true(&world.call(&marker, "owner_live", Args::default()).await?)
            .await?
        {
            world
                .call(
                    &partners,
                    "append",
                    Args::new([world.get(&marker, "pid").await?]),
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(&marker, "delegate_live", Args::default())
                    .await?,
            )
            .await?
            && (!world.get(&marker, "delegate_pid").await?.is_none())
        {
            world
                .call(
                    &partners,
                    "append",
                    Args::new([world.get(&marker, "delegate_pid").await?]),
                )
                .await?;
        }
        Ok(partners.clone())
    })
}

/// `hermes_cli.update_lock:read_live_update`
fn read_live_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let install_root = locals.take("install_root");
        let marker = {
            let first_1 = path.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.update_lock:update_marker_path",
                    Args::default(),
                )
                .await?
            }
        };
        let mut done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let _attempt = thing_4;
                let parsed = call(
                    world,
                    "hermes_cli.update_lock:_read_marker",
                    Args::new([marker.clone()]),
                )
                .await?;
                if parsed.is_none() {
                    return Ok(Flow::Return(Val::None));
                }
                let live = world.call(&parsed, "live_pid", Args::default()).await?;
                if !live.is_none() {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.update_lock:UpdateHolder",
                            Args::default().with("pid", live.clone()).with(
                                "age_seconds",
                                if !world.get(&parsed, "started_at").await?.is_none() {
                                    world.call(&parsed, "age", Args::default()).await?
                                } else {
                                    Val::Float(0.0)
                                },
                            ),
                        )
                        .await?,
                    ));
                }
                let verdict = call(
                    world,
                    "hermes_cli.update_lock:_reclaim_dead",
                    Args::new([marker.clone(), install_root.clone()]),
                )
                .await?;
                if equal(world, &verdict, &text("held")).await? {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.update_lock:UpdateHolder",
                            Args::default()
                                .with("pid", Val::Int(0))
                                .with("held", Val::Bool(true))
                                .with(
                                    "age_seconds",
                                    if !world.get(&parsed, "started_at").await?.is_none() {
                                        call(
                                            world,
                                            "builtins:max",
                                            Args::new([
                                                world.call(&parsed, "age", Args::default()).await?,
                                                Val::Float(0.0),
                                            ]),
                                        )
                                        .await?
                                    } else {
                                        Val::Float(0.0)
                                    },
                                ),
                        )
                        .await?,
                    ));
                }
                if !equal(world, &verdict, &text("live")).await? {
                    break;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not judge update marker %s: %s"),
                                marker.clone(),
                                exc.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_reclaim_dead`
fn reclaim_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let install_root = locals.take("install_root");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "hermes_cli.update_lock:marker_mutex",
                Args::new([path.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let current = call(
                    world,
                    "hermes_cli.update_lock:_read_marker",
                    Args::new([path.clone()]),
                )
                .await?;
                if current.is_none() {
                    return Ok(Flow::Return(text("absent")));
                }
                if !world
                    .call(&current, "live_pid", Args::default())
                    .await?
                    .is_none()
                {
                    return Ok(Flow::Return(text("live")));
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_lock:checkout_lock_held",
                            Args::new([install_root.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(text("held")));
                }
                let scope_4 = call(
                    world,
                    "hermes_cli.update_lock:suppress",
                    Args::new([world.name("builtins:FileNotFoundError")?]),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    world.call(&path, "unlink", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(text("reclaimed")));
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
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Left update marker %s for its current mutator: %s"),
                                path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("busy")));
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

/// `hermes_cli.update_lock:legacy_profile_claims`
fn legacy_profile_claims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut root = locals.take("root");
        root = if root.is_none() {
            world
                .get(
                    &call(
                        world,
                        "hermes_cli.update_lock:update_marker_path",
                        Args::default(),
                    )
                    .await?,
                    "parent",
                )
                .await?
        } else {
            root.clone()
        };
        let claims = list(vec![]);
        let scope_1 = call(
            world,
            "hermes_cli.update_lock:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &op(world, Op::Div, &root, &text("profiles")).await?,
                        "iterdir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let profile = thing_4;
                let marker = call(
                    world,
                    "hermes_cli.update_lock:_read_marker",
                    Args::new([op(
                        world,
                        Op::Div,
                        &profile,
                        &world.look_up("hermes_cli.update_lock:MARKER_NAME").await?,
                    )
                    .await?]),
                )
                .await?;
                if marker.is_none()
                    || world
                        .is_true(&world.get(&marker, "in_flight").await?)
                        .await?
                {
                    continue;
                }
                let live = world.call(&marker, "live_pid", Args::default()).await?;
                if world.is_true(&live).await? {
                    world
                        .call(
                            &claims,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.update_lock:UpdateHolder",
                                Args::default().with("pid", live.clone()).with(
                                    "age_seconds",
                                    world.call(&marker, "age", Args::default()).await?,
                                ),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(claims.clone())
    })
}

/// `hermes_cli.update_lock:describe_holder`
fn describe_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if !holder.is_none() && world.is_true(&world.get(&holder, "reason").await?).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("✗ Cannot lock this install for the update: ");
                shown_1 += &shown(world, &world.get(&holder, "reason").await?, ' ', "").await?;
                shown_1.push_str(".\n\n  Updating without the lock could let two updates corrupt the install, or run\n  under a Desktop app, gateway or installer that cannot see it. Make that path\n  writable (fix its owner or permissions, or remount a read-only filesystem\n  read-write), or run `hermes update` as the user that owns the install.");
                Val::from(shown_1)
            });
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([
                    call(
                        world,
                        "builtins:int",
                        Args::new([call(
                            world,
                            "builtins:max",
                            Args::new([
                                if holder.is_none() {
                                    Val::Int(0)
                                } else {
                                    world.get(&holder, "age_seconds").await?
                                },
                                Val::Int(0),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                    Val::Int(60),
                ]),
            )
            .await?,
        )
        .await?;
        let minutes = part_2;
        let seconds = part_3;
        let elapsed = if world.is_true(&minutes).await? {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &minutes, ' ', "").await?;
                shown_4.push_str("m ");
                shown_4 += &shown(world, &seconds, ' ', "").await?;
                shown_4.push_str("s");
                Val::from(shown_4)
            }
        } else {
            {
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &seconds, ' ', "").await?;
                shown_5.push_str("s");
                Val::from(shown_5)
            }
        };
        let mut who = if world.is_true(&holder).await?
            && world.is_true(&world.get(&holder, "pid").await?).await?
        {
            {
                let mut shown_6 = String::new();
                shown_6.push_str(", process ");
                shown_6 += &shown(world, &world.get(&holder, "pid").await?, ' ', "").await?;
                Val::from(shown_6)
            }
        } else {
            text("")
        };
        if !holder.is_none() && world.is_true(&world.get(&holder, "held").await?).await? {
            who = text("; its owner exited but a process it started still holds the checkout");
        }
        Ok({
            let mut shown_7 = String::new();
            shown_7.push_str("✗ Another Hermes update is already running (started ");
            shown_7 += &shown(world, &elapsed, ' ', "").await?;
            shown_7.push_str(" ago");
            shown_7 += &shown(world, &who, ' ', "").await?;
            shown_7.push_str(").\n\n  Running two at once would corrupt the install. Wait for it to finish\n  (watch `hermes logs`), or close the Desktop/dashboard window that\n  started it, then run `hermes update` again.");
            Val::from(shown_7)
        })
    })
}

/// `hermes_cli.update_lock:_try_lock`
fn try_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_lock_bytes",
                        Args::new([
                            fd.clone(),
                            world
                                .look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET")
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_lock_bytes",
                        Args::new([
                            fd.clone(),
                            op(
                                world,
                                Op::Add,
                                &world
                                    .look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET")
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            world.look_up("hermes_cli.update_lock:_LEASE_SLOTS").await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                call(
                    world,
                    "hermes_cli.update_lock:_unlock",
                    Args::new([fd.clone()]),
                )
                .await?;
                return Ok(Val::Bool(false));
            }
            call(
                world,
                "hermes_cli.update_lock:_unlock",
                Args::new([
                    fd.clone(),
                    op(
                        world,
                        Op::Add,
                        &world
                            .look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    world.look_up("hermes_cli.update_lock:_LEASE_SLOTS").await?,
                ]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let fcntl = world.look_up("fcntl").await?;
        let mut done_1 = block(async {
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        fd.clone(),
                        op(
                            world,
                            Op::Or,
                            &world.get(&fcntl, "LOCK_EX").await?,
                            &world.get(&fcntl, "LOCK_NB").await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BlockingIOError")?).await? {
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:_try_shared_lock`
fn try_shared_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let ctypes = world.look_up("ctypes").await?;
            let msvcrt = world.look_up("msvcrt").await?;
            let wintypes = world.look_up("ctypes.wintypes").await?;
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.update_lock:_windows_lockfile_api",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            let kernel32 = part_1;
            let overlapped = part_2;
            let handle = world
                .call(
                    &wintypes,
                    "HANDLE",
                    Args::new([world
                        .call(&msvcrt, "get_osfhandle", Args::new([fd.clone()]))
                        .await?]),
                )
                .await?;
            let span = op(
                world,
                Op::Add,
                &Val::Int(1),
                &world.look_up("hermes_cli.update_lock:_LEASE_SLOTS").await?,
            )
            .await?;
            if !(world.is_true(&world.call(&kernel32, "LockFileEx", Args::new([handle.clone(), world.look_up("hermes_cli.update_lock:_LOCKFILE_FAIL_IMMEDIATELY").await?, Val::Int(0), span.clone(), Val::Int(0), world.call(&ctypes, "byref", Args::new([world.call(&overlapped, "__call__", Args::default().with("Offset", world.look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET").await?)).await?])).await?])).await?).await?) {
return Ok(Val::Bool(false));
}
            world
                .call(
                    &kernel32,
                    "UnlockFileEx",
                    Args::new([
                        handle.clone(),
                        Val::Int(0),
                        span.clone(),
                        Val::Int(0),
                        world
                            .call(
                                &ctypes,
                                "byref",
                                Args::new([world
                                    .call(
                                        &overlapped,
                                        "__call__",
                                        Args::default().with(
                                            "Offset",
                                            world
                                                .look_up(
                                                    "hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET",
                                                )
                                                .await?,
                                        ),
                                    )
                                    .await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let fcntl = world.look_up("fcntl").await?;
        let mut done_3 = block(async {
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        fd.clone(),
                        op(
                            world,
                            Op::Or,
                            &world.get(&fcntl, "LOCK_SH").await?,
                            &world.get(&fcntl, "LOCK_NB").await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:BlockingIOError")?).await? {
                done_3 = block(async {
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:_lock_bytes`
fn lock_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let offset = locals.take("offset");
        let count = locals.take("count");
        let msvcrt = world.look_up("msvcrt").await?;
        call(
            world,
            "os:lseek",
            Args::new([
                fd.clone(),
                offset.clone(),
                world.look_up("os:SEEK_SET").await?,
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &msvcrt,
                    "locking",
                    Args::new([
                        fd.clone(),
                        world.get(&msvcrt, "LK_NBLCK").await?,
                        count.clone(),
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:_unlock`
fn unlock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let offset = locals.take("offset");
        let count = locals.take("count");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let msvcrt = world.look_up("msvcrt").await?;
            let scope_1 = call(
                world,
                "hermes_cli.update_lock:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                call(
                    world,
                    "os:lseek",
                    Args::new([
                        fd.clone(),
                        offset.clone(),
                        world.look_up("os:SEEK_SET").await?,
                    ]),
                )
                .await?;
                world
                    .call(
                        &msvcrt,
                        "locking",
                        Args::new([
                            fd.clone(),
                            world.get(&msvcrt, "LK_UNLCK").await?,
                            count.clone(),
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_take_lease`
fn take_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &world
                            .look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &world
                                .look_up("hermes_cli.update_lock:_WINDOWS_LOCK_OFFSET")
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &world.look_up("hermes_cli.update_lock:_LEASE_SLOTS").await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let offset = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_lock_bytes",
                        Args::new([fd.clone(), offset.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(offset.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_inherited_lock_fd`
fn inherited_lock_fd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let mut target = Val::None;
        let mut candidates = Val::None;
        let mut done_1 = block(async {
            target = call(world, "os:stat", Args::new([path.clone()])).await?;
            let fd_dir = if world
                .is_true(&call(world, "posixpath:isdir", Args::new([text("/proc/self/fd")])).await?)
                .await?
            {
                text("/proc/self/fd")
            } else {
                text("/dev/fd")
            };
            candidates = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(world, "os:listdir", Args::new([fd_dir.clone()])).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let name = thing_4;
                    if !(world
                        .is_true(&world.call(&name, "isdigit", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(call(world, "builtins:int", Args::new([name.clone()])).await?);
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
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
        let fcntl = world.look_up("fcntl").await?;
        let mut st = Val::None;
        let mut each_6 = Each::of(world, &candidates).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let fd = thing_7;
            let mut done_8 = block(async {
                if !(world
                    .is_true(&call(world, "os:get_inheritable", Args::new([fd.clone()])).await?)
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                st = call(world, "os:fstat", Args::new([fd.clone()])).await?;
                if !equal(
                    world,
                    &Val::tuple([
                        world.get(&st, "st_dev").await?,
                        world.get(&st, "st_ino").await?,
                    ]),
                    &Val::tuple([
                        world.get(&target, "st_dev").await?,
                        world.get(&target, "st_ino").await?,
                    ]),
                )
                .await?
                {
                    return Ok(Flow::Continue);
                }
                world
                    .call(
                        &fcntl,
                        "flock",
                        Args::new([
                            fd.clone(),
                            op(
                                world,
                                Op::Or,
                                &world.get(&fcntl, "LOCK_EX").await?,
                                &world.get(&fcntl, "LOCK_NB").await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(fd.clone()));
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    done_8 = block(async {
                        return Ok(Flow::Continue);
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
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_lock_holder`
fn lock_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd_or_path = locals.take("fd_or_path");
        let raw = {
            let first_1 = call(
                world,
                "hermes_cli.update_lock:_read_bytes",
                Args::new([fd_or_path.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::from(Vec::new())
            }
        };
        let parsed = call(
            world,
            "hermes_cli.update_lock:_parse_marker",
            Args::new([raw.clone()]),
        )
        .await?;
        let age = if world
            .is_true(&world.get(&parsed, "started_at").await?)
            .await?
        {
            world.call(&parsed, "age", Args::default()).await?
        } else {
            Val::Float(0.0)
        };
        if (ordered(
            world,
            &world.get(&parsed, "pid").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && matches!(
                call(
                    world,
                    "hermes_cli.update_lock:incarnation_live",
                    Args::new([
                        world.get(&parsed, "pid").await?,
                        world.get(&parsed, "create_time").await?
                    ])
                )
                .await?,
                Val::Bool(false)
            )
        {
            return call(
                world,
                "hermes_cli.update_lock:UpdateHolder",
                Args::default()
                    .with("pid", Val::Int(0))
                    .with("age_seconds", age.clone())
                    .with("held", Val::Bool(true)),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.update_lock:UpdateHolder",
            Args::default()
                .with(
                    "pid",
                    call(
                        world,
                        "builtins:max",
                        Args::new([world.get(&parsed, "pid").await?, Val::Int(0)]),
                    )
                    .await?,
                )
                .with("age_seconds", age.clone()),
        )
        .await
    })
}

/// `hermes_cli.update_lock:_open_lock_file`
fn open_lock_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let binary = op(
            world,
            Op::Or,
            &call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("os").await?, text("O_BINARY"), Val::Int(0)]),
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
        let mut denied = Val::None;
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "os:open",
                    Args::new([
                        path.clone(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_RDWR").await?,
                                &world.look_up("os:O_CREAT").await?,
                            )
                            .await?,
                            &binary,
                        )
                        .await?,
                        Val::Int(420),
                    ]),
                )
                .await?,
                Val::Bool(true),
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    denied = exc.clone();
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, {
                        let first_3 = world.get(&exc, "strerror").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            exc.clone()
                        }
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
        let mut done_4 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "os:open",
                    Args::new([
                        path.clone(),
                        op(world, Op::Or, &world.look_up("os:O_RDONLY").await?, &binary).await?,
                    ]),
                )
                .await?,
                Val::Bool(false),
            ])));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, {
                        let first_6 = world.get(&denied, "strerror").await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            denied.clone()
                        }
                    }])));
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

/// `hermes_cli.update_lock:_acquire_checkout`
fn acquire_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        let path = call(
            world,
            "hermes_cli.update_lock:checkout_lock_path",
            Args::new([install_root.clone()]),
        )
        .await?;
        if (!world
            .look_up("hermes_cli.update_lock:_HELD")
            .await?
            .is_none())
            && (equal(
                world,
                &item(
                    world,
                    &world.look_up("hermes_cli.update_lock:_HELD").await?,
                    &text("path"),
                )
                .await?,
                &call(world, "builtins:str", Args::new([path.clone()])).await?,
            )
            .await?)
        {
            let own_1 = world.look_up("hermes_cli.update_lock:_HELD").await?;
            let index_2 = text("depth");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_1, &index_2).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
            return Ok(Val::None);
        }
        let inherited = call(
            world,
            "hermes_cli.update_lock:_inherited_lock_fd",
            Args::new([path.clone()]),
        )
        .await?;
        if !inherited.is_none() {
            put_global(world, "hermes_cli.update_lock", "_HELD", {
                let new_3 = NewDict::default();
                new_3.put(
                    text("path"),
                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                );
                new_3.put(text("fd"), inherited.clone());
                new_3.put(text("owned"), Val::Bool(false));
                new_3.put(text("depth"), Val::Int(1));
                new_3.done()
            })
            .await?;
            return Ok(Val::None);
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.update_lock:_open_lock_file",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let fd = part_4;
        let writable = part_5;
        if fd.is_none() {
            return call(world, "hermes_cli.update_lock:UpdateHolder", Args::default().with("pid", Val::Int(0)).with("age_seconds", Val::Float(0.0)).with("reason", { let mut shown_6 = String::new();
shown_6 += &shown(world, &path, ' ', "").await?;
shown_6.push_str(" is not writable (");
shown_6 += &shown(world, &writable, ' ', "").await?;
shown_6.push_str("); the update locks the checkout there, in its git directory, which git must write too");
Val::from(shown_6) })).await;
        }
        let found = call(world, "os:fstat", Args::new([fd.clone()])).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_lock:S_ISREG",
                    Args::new([world.get(&found, "st_mode").await?]),
                )
                .await?,
            )
            .await?)
            || (!equal(world, &world.get(&found, "st_nlink").await?, &Val::Int(1)).await?)
        {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            return call(
                world,
                "hermes_cli.update_lock:UpdateHolder",
                Args::default()
                    .with("pid", Val::Int(0))
                    .with("age_seconds", Val::Float(0.0))
                    .with("reason", {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &path, ' ', "").await?;
                        shown_7.push_str(" is not a regular single-link file; delete it");
                        Val::from(shown_7)
                    }),
            )
            .await;
        }
        let mut done_8 = block(async {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_lock_with_contention_wait",
                        Args::new([fd.clone(), path.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_lock:_held_by_our_windows_ancestor",
                            Args::new([path.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    let lease = call(
                        world,
                        "hermes_cli.update_lock:_take_lease",
                        Args::new([fd.clone()]),
                    )
                    .await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_held_by_our_windows_ancestor",
                                Args::new([path.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        put_global(world, "hermes_cli.update_lock", "_HELD", {
                            let new_9 = NewDict::default();
                            new_9.put(
                                text("path"),
                                call(world, "builtins:str", Args::new([path.clone()])).await?,
                            );
                            new_9.put(text("fd"), Val::None);
                            new_9.put(text("owned"), Val::Bool(false));
                            new_9.put(text("depth"), Val::Int(1));
                            new_9.put(
                                text("lease"),
                                if lease.is_none() {
                                    Val::None
                                } else {
                                    Val::tuple([fd.clone(), lease.clone()])
                                },
                            );
                            new_9.done()
                        })
                        .await?;
                        if lease.is_none() {
                            call(world, "os:close", Args::new([fd.clone()])).await?;
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                    if !lease.is_none() {
                        call(
                            world,
                            "hermes_cli.update_lock:_unlock",
                            Args::new([fd.clone(), lease.clone()]),
                        )
                        .await?;
                    }
                }
                call(world, "os:close", Args::new([fd.clone()])).await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.update_lock:_lock_holder",
                        Args::new([path.clone()]),
                    )
                    .await?,
                ));
            }
            if (!matches!(writable.clone(), Val::Bool(true)))
                && (equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
            {
                call(
                    world,
                    "hermes_cli.update_lock:_unlock",
                    Args::new([fd.clone()]),
                )
                .await?;
                call(world, "os:close", Args::new([fd.clone()])).await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.update_lock:UpdateHolder",
                        Args::default()
                            .with("pid", Val::Int(0))
                            .with("age_seconds", Val::Float(0.0))
                            .with("reason", {
                                let mut shown_10 = String::new();
                                shown_10 += &shown(world, &path, ' ', "").await?;
                                shown_10
                                    .push_str(" is read-only; delete it or fix its permissions");
                                Val::from(shown_10)
                            }),
                    )
                    .await?,
                ));
            }
            if matches!(writable.clone(), Val::Bool(true)) {
                let record = world
                    .call(
                        &{
                            let mut shown_11 = String::new();
                            shown_11 += &shown(
                                world,
                                &call(world, "os:getpid", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_11.push_str("\n");
                            shown_11 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:int",
                                    Args::new([call(world, "time:time", Args::default()).await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_11.push_str("\n");
                            shown_11 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.update_lock:_identity_line",
                                    Args::default(),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_11.push_str("\n");
                            Val::from(shown_11)
                        },
                        "encode",
                        Args::default(),
                    )
                    .await?;
                call(
                    world,
                    "os:lseek",
                    Args::new([fd.clone(), Val::Int(0), world.look_up("os:SEEK_SET").await?]),
                )
                .await?;
                call(world, "os:ftruncate", Args::new([fd.clone(), Val::Int(0)])).await?;
                call(world, "os:write", Args::new([fd.clone(), record.clone()])).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_8 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_12.clone());
                done_8 = block(async {
                    call(
                        world,
                        "hermes_cli.update_lock:_unlock",
                        Args::new([fd.clone()]),
                    )
                    .await?;
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.update_lock:UpdateHolder",
                            Args::default()
                                .with("pid", Val::Int(0))
                                .with("age_seconds", Val::Float(0.0))
                                .with("reason", {
                                    let mut shown_13 = String::new();
                                    shown_13 += &shown(world, &path, ' ', "").await?;
                                    shown_13.push_str(" could not be locked (");
                                    shown_13 += &shown(world, &exc, ' ', "").await?;
                                    shown_13.push_str(")");
                                    Val::from(shown_13)
                                }),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_global(world, "hermes_cli.update_lock", "_HELD", {
            let new_14 = NewDict::default();
            new_14.put(
                text("path"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
            );
            new_14.put(text("fd"), fd.clone());
            new_14.put(text("owned"), Val::Bool(true));
            new_14.put(text("depth"), Val::Int(1));
            new_14.done()
        })
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_lock_with_contention_wait`
fn lock_with_contention_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let path = locals.take("path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_lock:_try_lock",
                    Args::new([fd.clone()]),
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
                    "hermes_cli.update_lock:_held_by_our_windows_ancestor",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world
                .look_up("hermes_cli.update_lock:CHECKOUT_CONTENTION_WAIT_SECONDS")
                .await?,
        )
        .await?;
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(world, "time:sleep", Args::new([Val::Float(0.02)])).await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_try_lock",
                        Args::new([fd.clone()]),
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

/// `hermes_cli.update_lock:_held_by_our_windows_ancestor`
fn held_by_our_windows_ancestor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::Bool(false));
        }
        let record = call(
            world,
            "hermes_cli.update_lock:_parse_marker",
            Args::new([{
                let first_1 = call(
                    world,
                    "hermes_cli.update_lock:_read_bytes",
                    Args::new([path.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::from(Vec::new())
                }
            }]),
        )
        .await?;
        if (world.get(&record, "started_at").await?.is_none())
            || (equal(
                world,
                &world.get(&record, "pid").await?,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_2 = Val::Bool(matches!(
                call(
                    world,
                    "hermes_cli.update_lock:incarnation_live",
                    Args::new([
                        world.get(&record, "pid").await?,
                        world.get(&record, "create_time").await?
                    ])
                )
                .await?,
                Val::Bool(true)
            ));
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "hermes_cli.update_lock:_is_ancestor_pid",
                    Args::new([world.get(&record, "pid").await?]),
                )
                .await?
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.update_lock:_release_checkout`
fn release_checkout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .look_up("hermes_cli.update_lock:_HELD")
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let own_1 = world.look_up("hermes_cli.update_lock:_HELD").await?;
        let index_2 = text("depth");
        let new = change(
            world,
            Op::Sub,
            &item(world, &own_1, &index_2).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_1, &index_2, new).await?;
        if ordered(
            world,
            &item(
                world,
                &world.look_up("hermes_cli.update_lock:_HELD").await?,
                &text("depth"),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.look_up("hermes_cli.update_lock:_HELD").await?,
                Val::None,
            ]),
        )
        .await?;
        let held = part_3;
        put_global(world, "hermes_cli.update_lock", "_HELD", part_4).await?;
        if world
            .is_true(&world.call(&held, "get", Args::new([text("lease")])).await?)
            .await?
        {
            let [part_5, part_6] =
                unpack(world, &item(world, &held, &text("lease")).await?).await?;
            let lease_fd = part_5;
            let offset = part_6;
            call(
                world,
                "hermes_cli.update_lock:_unlock",
                Args::new([lease_fd.clone(), offset.clone()]),
            )
            .await?;
            let scope_7 = call(
                world,
                "hermes_cli.update_lock:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                call(world, "os:close", Args::new([lease_fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(&item(world, &held, &text("owned")).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.update_lock:_unlock",
                Args::new([item(world, &held, &text("fd")).await?]),
            )
            .await?;
            let scope_9 = call(
                world,
                "hermes_cli.update_lock:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                call(
                    world,
                    "os:close",
                    Args::new([item(world, &held, &text("fd")).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:checkout_lock_fds`
fn checkout_lock_fds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::tuple([]));
        }
        if !world
            .look_up("hermes_cli.update_lock:_HELD")
            .await?
            .is_none()
        {
            return Ok(
                if item(
                    world,
                    &world.look_up("hermes_cli.update_lock:_HELD").await?,
                    &text("fd"),
                )
                .await?
                .is_none()
                {
                    Val::tuple([])
                } else {
                    Val::tuple([item(
                        world,
                        &world.look_up("hermes_cli.update_lock:_HELD").await?,
                        &text("fd"),
                    )
                    .await?])
                },
            );
        }
        let fd = call(
            world,
            "hermes_cli.update_lock:_inherited_lock_fd",
            Args::new([call(
                world,
                "hermes_cli.update_lock:checkout_lock_path",
                Args::new([install_root.clone()]),
            )
            .await?]),
        )
        .await?;
        Ok(if fd.is_none() {
            Val::tuple([])
        } else {
            Val::tuple([fd.clone()])
        })
    })
}

/// `hermes_cli.update_lock:custody_spawn_kwargs`
fn custody_spawn_kwargs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if (equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
            || (world
                .look_up("hermes_cli.update_lock:_HELD")
                .await?
                .is_none())
            || (item(
                world,
                &world.look_up("hermes_cli.update_lock:_HELD").await?,
                &text("fd"),
            )
            .await?
            .is_none())
        {
            return Ok(NewDict::default().done());
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("pass_fds"),
                Val::tuple([item(
                    world,
                    &world.look_up("hermes_cli.update_lock:_HELD").await?,
                    &text("fd"),
                )
                .await?]),
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.update_lock:bind_child_to_update_tree`
fn bind_child_to_update_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.update_lock:_bind_to_kill_on_close_job",
                Args::new([proc.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "warning",
                            Args::new([
                                text("Could not bind update child %s to the update's job: %s"),
                                world.get(&proc, "pid").await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(exc.clone()));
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

/// `hermes_cli.update_lock:resume_suspended_child`
fn resume_suspended_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let ctypes = world.look_up("ctypes").await?;
        let ntdll = world
            .call(&ctypes, "WinDLL", Args::new([text("ntdll")]))
            .await?;
        let new_1 = list(vec![world.get(&ctypes, "c_void_p").await?]);
        world
            .set(
                &world.get(&ntdll, "NtResumeProcess").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&ctypes, "c_long").await?;
        world
            .set(
                &world.get(&ntdll, "NtResumeProcess").await?,
                "restype",
                new_2,
            )
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &ntdll,
                    "NtResumeProcess",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([world.get(&proc, "_handle").await?]),
                    )
                    .await?]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            world.call(&proc, "kill", Args::default()).await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("could not resume update child ");
                        shown_3 += &shown(world, &world.get(&proc, "pid").await?, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:_bind_to_kill_on_close_job`
fn bind_to_kill_on_close_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        call(
            world,
            "hermes_cli.update_lock:assign_to_job",
            Args::new([
                call(
                    world,
                    "hermes_cli.update_lock:update_tree_job",
                    Args::default(),
                )
                .await?,
                proc.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:assign_to_job`
fn assign_to_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let proc = locals.take("proc");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = list(vec![
            world.get(&wintypes, "HANDLE").await?,
            world.get(&wintypes, "HANDLE").await?,
        ]);
        world
            .set(
                &world.get(&kernel32, "AssignProcessToJobObject").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&kernel32, "AssignProcessToJobObject").await?,
                "restype",
                new_2,
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &kernel32,
                        "AssignProcessToJobObject",
                        Args::new([
                            job.clone(),
                            call(
                                world,
                                "builtins:int",
                                Args::new([world.get(&proc, "_handle").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &ctypes,
                        "WinError",
                        Args::new([world
                            .call(&ctypes, "get_last_error", Args::default())
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:update_tree_job`
fn update_tree_job(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&world.look_up("hermes_cli.update_lock:_JOBS").await?)
            .await?
        {
            return item(
                world,
                &world.look_up("hermes_cli.update_lock:_JOBS").await?,
                &Val::Int(0),
            )
            .await;
        }
        let job = call(
            world,
            "hermes_cli.update_lock:new_kill_on_close_job",
            Args::new([Val::Int(2048)]),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.update_lock:_JOBS").await?,
                "append",
                Args::new([job.clone()]),
            )
            .await?;
        Ok(job.clone())
    })
}

/// `hermes_cli.update_lock:call_relaunched`
fn call_relaunched(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut job = Val::None;
        let mut done_1 = block(async {
            job = call(
                world,
                "hermes_cli.update_lock:new_kill_on_close_job",
                Args::new([Val::Int(4096)]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    job = Val::None;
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
        let scope_3 = call(
            world,
            "subprocess:Popen",
            Args::new([command.clone()]).with(
                "creationflags",
                if world.is_true(&job).await? {
                    world
                        .look_up("hermes_cli.update_lock:CREATE_SUSPENDED")
                        .await?
                } else {
                    Val::Int(0)
                },
            ),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let proc = entered_5;
            let mut done_6 = block(async {
                if world.is_true(&job).await? {
                    let scope_7 = call(
                        world,
                        "hermes_cli.update_lock:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        call(
                            world,
                            "hermes_cli.update_lock:assign_to_job",
                            Args::new([job.clone(), proc.clone()]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_7, done_8).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    call(
                        world,
                        "hermes_cli.update_lock:resume_suspended_child",
                        Args::new([proc.clone()]),
                    )
                    .await?;
                }
                return Ok(Flow::Return(
                    world.call(&proc, "wait", Args::default()).await?,
                ));
            })
            .await;
            if let Err(error_9) = &done_6 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:BaseException")?).await? {
                    done_6 = block(async {
                        world.call(&proc, "kill", Args::default()).await?;
                        return Err(error_9.clone());
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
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

/// `hermes_cli.update_lock:holds_checkout_lock`
fn holds_checkout_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        Ok(Val::Bool(
            (!world
                .look_up("hermes_cli.update_lock:_HELD")
                .await?
                .is_none())
                && (equal(
                    world,
                    &call(
                        world,
                        "posixpath:realpath",
                        Args::new([item(
                            world,
                            &world.look_up("hermes_cli.update_lock:_HELD").await?,
                            &text("path"),
                        )
                        .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:realpath",
                        Args::new([call(
                            world,
                            "hermes_cli.update_lock:checkout_lock_path",
                            Args::new([install_root.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.update_lock:update_in_progress`
fn update_in_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        Ok({
            let first_1 = Val::Bool(
                !call(
                    world,
                    "hermes_cli.update_lock:read_live_update",
                    Args::default().with("install_root", install_root.clone()),
                )
                .await?
                .is_none(),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.update_lock:checkout_lock_held",
                    Args::new([install_root.clone()]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.update_lock:checkout_lock_held`
fn checkout_lock_held(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install_root = locals.take("install_root");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_lock:holds_checkout_lock",
                    Args::new([install_root.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let path = call(
            world,
            "hermes_cli.update_lock:checkout_lock_path",
            Args::new([install_root.clone()]),
        )
        .await?;
        let mut fd = Val::None;
        let mut done_1 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_RDONLY").await?,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([world.look_up("os").await?, text("O_BINARY"), Val::Int(0)]),
                        )
                        .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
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
        let mut done_3 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_lock:_try_shared_lock",
                            Args::new([fd.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_5 = block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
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

/// `hermes_cli.update_lock:_publish_exclusive`
fn publish_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let body = locals.take("body");
        let tmp = call(
            world,
            "hermes_cli.update_lock:_tmp_sibling",
            Args::new([path.clone()]),
        )
        .await?;
        let done_1 = block(async {
let scope_2 = call(world, "builtins:open", Args::new([tmp.clone(), text("xb")])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let fh = entered_4;
world.call(&fh, "write", Args::new([body.clone()])).await?;
world.call(&fh, "flush", Args::default()).await?;
call(world, "os:fsync", Args::new([world.call(&fh, "fileno", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut done_5 = block(async {
call(world, "os:link", Args::new([tmp.clone(), path.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
if let Err(error_6) = &done_5 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.name("builtins:FileExistsError")?).await? {
done_5 = block(async {
return Ok(Flow::Return(Val::Bool(false)));
}).await;
} else if takes(world, &error_6, &Val::tuple([world.name("builtins:OSError")?, world.name("builtins:AttributeError")?])).await? {
let exc = Val::from(error_6.clone());
done_5 = block(async {
world.call(&world.look_up("hermes_cli.update_lock:logger").await?, "debug", Args::new([text("No hard link for the update marker (%s); exclusive create instead"), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_5? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        let end_7 = block(async {
            let scope_8 = call(
                world,
                "hermes_cli.update_lock:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                world.call(&tmp, "unlink", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut fd = Val::None;
        let mut done_10 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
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
                            Args::new([world.look_up("os").await?, text("O_BINARY"), Val::Int(0)]),
                        )
                        .await?,
                    )
                    .await?,
                    Val::Int(420),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:FileExistsError")?).await? {
                done_10 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let made = call(world, "os:fstat", Args::new([fd.clone()])).await?;
        let mut done_12 = block(async {
            if !equal(
                world,
                &call(world, "os:write", Args::new([fd.clone(), body.clone()])).await?,
                &call(world, "builtins:len", Args::new([body.clone()])).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([world.look_up("errno:ENOSPC").await?, {
                            let mut shown_13 = String::new();
                            shown_13.push_str("short write publishing ");
                            shown_13 += &shown(world, &path, ' ', "").await?;
                            Val::from(shown_13)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            call(world, "os:fsync", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_12 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:BaseException")?).await? {
                done_12 = block(async {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    let scope_15 = call(
                        world,
                        "hermes_cli.update_lock:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_15).await?;
                    let done_16 = block(async {
                        let scope_17 = call(
                            world,
                            "hermes_cli.update_lock:marker_mutex",
                            Args::new([path.clone()]),
                        )
                        .await?;
                        enter(world, &scope_17).await?;
                        let done_18 = block(async {
                            let now = call(world, "os:stat", Args::new([path.clone()])).await?;
                            if equal(
                                world,
                                &Val::tuple([
                                    world.get(&now, "st_dev").await?,
                                    world.get(&now, "st_ino").await?,
                                ]),
                                &Val::tuple([
                                    world.get(&made, "st_dev").await?,
                                    world.get(&made, "st_ino").await?,
                                ]),
                            )
                            .await?
                            {
                                world.call(&path, "unlink", Args::default()).await?;
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_17, done_18).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_15, done_16).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_14.clone());
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:close", Args::new([fd.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:_marker_unwritable`
fn marker_unwritable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let exc = locals.take("exc");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &path, ' ', "").await?;
            shown_1.push_str(" is not writable (");
            shown_1 += &shown(world, &exc, ' ', "").await?;
            shown_1.push_str("); the update records itself there so the Desktop app, gateways, installers and other updaters wait for it");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.update_lock:UpdateLock.__init__`
fn update_lock_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let install_root = locals.take("install_root");
        let checkout_first = locals.take("checkout_first");
        world
            .set(&this, "path", {
                let first_1 = path.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.update_lock:update_marker_path",
                        Args::default(),
                    )
                    .await?
                }
            })
            .await?;
        world
            .set(
                &this,
                "install_root",
                if install_root.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "hermes_cli.update_lock:Path",
                        Args::new([install_root.clone()]),
                    )
                    .await?
                },
            )
            .await?;
        world
            .set(&this, "checkout_first", checkout_first.clone())
            .await?;
        world.set(&this, "acquired", Val::Bool(false)).await?;
        world.set(&this, "holder", Val::None).await?;
        world.set(&this, "_claimed", Val::Bool(false)).await?;
        world.set(&this, "_checkout", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:UpdateLock.acquire`
fn update_lock_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!world.get(&this, "install_root").await?.is_none())
            && world
                .is_true(&world.get(&this, "checkout_first").await?)
                .await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "acquire_checkout",
                            Args::new([world.get(&this, "install_root").await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut ok_ = Val::None;
        let mut done_1 = block(async {
            ok_ = world.call(&this, "_claim_marker", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world.call(&this, "_drop_checkout", Args::default()).await?;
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
        if !world.is_true(&ok_).await? {
            world.call(&this, "_drop_checkout", Args::default()).await?;
            return Ok(Val::Bool(false));
        }
        let key = call(
            world,
            "builtins:str",
            Args::new([world.get(&this, "path").await?]),
        )
        .await?;
        let new_3 = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                    "get",
                    Args::new([key.clone(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        put_item(
            world,
            &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
            &key,
            new_3,
        )
        .await?;
        world.set(&this, "_claimed", Val::Bool(true)).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:UpdateLock.acquire_checkout`
fn update_lock_acquire_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let install_root = locals.take("install_root");
        if world.is_true(&world.get(&this, "_checkout").await?).await? {
            return Ok(Val::Bool(true));
        }
        let refused = call(
            world,
            "hermes_cli.update_lock:_acquire_checkout",
            Args::new([call(
                world,
                "hermes_cli.update_lock:Path",
                Args::new([install_root.clone()]),
            )
            .await?]),
        )
        .await?;
        if !refused.is_none() {
            world.set(&this, "holder", refused.clone()).await?;
            return Ok(Val::Bool(false));
        }
        world.set(&this, "_checkout", Val::Bool(true)).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:UpdateLock._claim_marker`
fn update_lock_claim_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut exc = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "path.parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .set(
                            &this,
                            "holder",
                            call(
                                world,
                                "hermes_cli.update_lock:UpdateHolder",
                                Args::default()
                                    .with("pid", Val::Int(0))
                                    .with("age_seconds", Val::Float(0.0))
                                    .with(
                                        "reason",
                                        call(
                                            world,
                                            "hermes_cli.update_lock:_marker_unwritable",
                                            Args::new([
                                                world.get(&this, "path.parent").await?,
                                                exc.clone(),
                                            ]),
                                        )
                                        .await?,
                                    ),
                            )
                            .await?,
                        )
                        .await?;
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
        call(
            world,
            "hermes_cli.update_lock:_sweep_dead_tmp_siblings",
            Args::new([world.get(&this, "path").await?]),
        )
        .await?;
        if world
            .call(
                &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                "get",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "path").await?]),
                )
                .await?]),
            )
            .await?
            .is_none()
        {
            let legacy = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.update_lock:legacy_profile_claims",
                        Args::new([world.get(&this, "path.parent").await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let claim = thing_5;
                    if !(!(world
                        .is_true(
                            &world
                                .call(
                                    &this,
                                    "_is_partner",
                                    Args::new([world.get(&claim, "pid").await?]),
                                )
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_3.push(claim.clone());
                }
                all_3
            });
            if world.is_true(&legacy).await? {
                world
                    .set(&this, "holder", item(world, &legacy, &Val::Int(0)).await?)
                    .await?;
                return Ok(Val::Bool(false));
            }
        }
        let body = world
            .call(
                &{
                    let mut shown_6 = String::new();
                    shown_6 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str("\n");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([call(world, "time:time", Args::default()).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str("\n");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.update_lock:_identity_line",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str("\n");
                    Val::from(shown_6)
                },
                "encode",
                Args::default(),
            )
            .await?;
        let mut done_7 = block(async {
            let mut existing = Val::None;
            let mut each_8 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let _attempt = thing_9;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_lock:_publish_exclusive",
                            Args::new([world.get(&this, "path").await?, body.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.set(&this, "acquired", Val::Bool(true)).await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                let scope_10 = call(
                    world,
                    "hermes_cli.update_lock:marker_mutex",
                    Args::new([world.get(&this, "path").await?]),
                )
                .await?;
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    existing = call(
                        world,
                        "hermes_cli.update_lock:_read_marker",
                        Args::new([world.get(&this, "path").await?]),
                    )
                    .await?;
                    if existing.is_none() {
                        return Ok(Flow::Continue);
                    }
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_live_partners",
                                Args::new([existing.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            world
                                .call(&this, "_adopt_or_refuse", Args::new([existing.clone()]))
                                .await?,
                        ));
                    }
                    if world
                        .is_true(
                            &world
                                .call(&this, "_checkout_held_elsewhere", Args::default())
                                .await?,
                        )
                        .await?
                    {
                        world
                            .set(
                                &this,
                                "holder",
                                call(
                                    world,
                                    "hermes_cli.update_lock:UpdateHolder",
                                    Args::default()
                                        .with("pid", Val::Int(0))
                                        .with("held", Val::Bool(true))
                                        .with(
                                            "age_seconds",
                                            if !world.get(&existing, "started_at").await?.is_none()
                                            {
                                                call(
                                                    world,
                                                    "builtins:max",
                                                    Args::new([
                                                        world
                                                            .call(&existing, "age", Args::default())
                                                            .await?,
                                                        Val::Float(0.0),
                                                    ]),
                                                )
                                                .await?
                                            } else {
                                                Val::Float(0.0)
                                            },
                                        ),
                                )
                                .await?,
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let scope_12 = call(
                        world,
                        "hermes_cli.update_lock:suppress",
                        Args::new([world.name("builtins:FileNotFoundError")?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        world
                            .call(&world.get(&this, "path").await?, "unlink", Args::default())
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_12, done_13).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_publish_exclusive",
                                Args::new([world.get(&this, "path").await?, body.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world.set(&this, "acquired", Val::Bool(true)).await?;
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_10, done_11).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_7 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &world.look_up("hermes_cli.update_lock:MarkerBusy").await?,
            )
            .await?
            {
                done_7 = block(async {
                    world
                        .set(
                            &this,
                            "holder",
                            call(
                                world,
                                "hermes_cli.update_lock:UpdateHolder",
                                Args::default()
                                    .with("pid", Val::Int(0))
                                    .with("age_seconds", Val::Float(0.0)),
                            )
                            .await?,
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_14, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_14.clone());
                done_7 = block(async {
                    world
                        .set(
                            &this,
                            "holder",
                            call(
                                world,
                                "hermes_cli.update_lock:UpdateHolder",
                                Args::default()
                                    .with("pid", Val::Int(0))
                                    .with("age_seconds", Val::Float(0.0))
                                    .with(
                                        "reason",
                                        call(
                                            world,
                                            "hermes_cli.update_lock:_marker_unwritable",
                                            Args::new([
                                                world.get(&this, "path").await?,
                                                exc.clone(),
                                            ]),
                                        )
                                        .await?,
                                    ),
                            )
                            .await?,
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .set(&this, "holder", {
                let first_15 = call(
                    world,
                    "hermes_cli.update_lock:read_live_update",
                    Args::default()
                        .with("path", world.get(&this, "path").await?)
                        .with("install_root", world.get(&this, "install_root").await?),
                )
                .await?;
                if world.is_true(&first_15).await? {
                    first_15
                } else {
                    call(
                        world,
                        "hermes_cli.update_lock:UpdateHolder",
                        Args::default()
                            .with("pid", Val::Int(0))
                            .with("age_seconds", Val::Float(0.0)),
                    )
                    .await?
                }
            })
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.update_lock:UpdateLock._checkout_held_elsewhere`
fn update_lock_checkout_held_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "_checkout").await?).await? {
            return Ok(Val::Bool(false));
        }
        let path = call(
            world,
            "hermes_cli.update_lock:checkout_lock_path",
            Args::new([world.get(&this, "install_root").await?]),
        )
        .await?;
        if (!world
            .look_up("hermes_cli.update_lock:_HELD")
            .await?
            .is_none())
            && (equal(
                world,
                &item(
                    world,
                    &world.look_up("hermes_cli.update_lock:_HELD").await?,
                    &text("path"),
                )
                .await?,
                &call(world, "builtins:str", Args::new([path.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.update_lock:checkout_lock_held",
                Args::new([world.get(&this, "install_root").await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    call(
                        world,
                        "hermes_cli.update_lock:_inherited_lock_fd",
                        Args::new([path.clone()]),
                    )
                    .await?
                    .is_none(),
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.update_lock:UpdateLock._is_partner`
fn update_lock_is_partner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        Ok({
            let first_3 = Val::Bool(
                equal(
                    world,
                    &pid,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_2 = pid.clone();
                        if world.is_true(&first_2).await? {
                            {
                                let first_1 = Val::Bool(
                                    equal(
                                        world,
                                        &pid,
                                        &call(
                                            world,
                                            "hermes_cli.update_lock:_handoff_pid",
                                            Args::default(),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                );
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    call(
                                        world,
                                        "hermes_cli.update_lock:_is_ancestor_pid",
                                        Args::new([pid.clone()]),
                                    )
                                    .await?
                                }
                            }
                        } else {
                            first_2
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.update_lock:UpdateLock._adopt_or_refuse`
fn update_lock_adopt_or_refuse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let existing = locals.take("existing");
        let partners = call(
            world,
            "hermes_cli.update_lock:_live_partners",
            Args::new([existing.clone()]),
        )
        .await?;
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &partners).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(&this, "_is_partner", Args::new([p.clone()]))
                            .await?,
                    )
                    .await?
                    && ((equal(world, &p, &call(world, "os:getpid", Args::default()).await?)
                        .await?)
                        || !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.update_lock:_runtime_host_below",
                                    Args::new([p.clone()]),
                                )
                                .await?,
                            )
                            .await?)))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            world
                .set(
                    &this,
                    "holder",
                    call(
                        world,
                        "hermes_cli.update_lock:UpdateHolder",
                        Args::default()
                            .with("pid", item(world, &partners, &Val::Int(0)).await?)
                            .with(
                                "age_seconds",
                                if world
                                    .is_true(&world.get(&existing, "started_at").await?)
                                    .await?
                                {
                                    world.call(&existing, "age", Args::default()).await?
                                } else {
                                    Val::Float(0.0)
                                },
                            ),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let own = call(
            world,
            "hermes_cli.update_lock:_identity_line",
            Args::default(),
        )
        .await?;
        if (!contains(
            world,
            &partners,
            &call(world, "os:getpid", Args::default()).await?,
        )
        .await?)
            && (!contains(
                world,
                &partners,
                &world.get(&existing, "delegate_pid").await?,
            )
            .await?)
            && (!world.get(&existing, "create_time").await?.is_none())
            && world.is_true(&own).await?
        {
            let base = if world
                .is_true(
                    &world
                        .call(
                            &world.get(&existing, "base").await?,
                            "endswith",
                            Args::new([Val::from(vec![10])]),
                        )
                        .await?,
                )
                .await?
            {
                world.get(&existing, "base").await?
            } else {
                op(
                    world,
                    Op::Add,
                    &world.get(&existing, "base").await?,
                    &Val::from(vec![10]),
                )
                .await?
            };
            let delegated = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &base,
                    &world
                        .call(
                            &{
                                let mut shown_5 = String::new();
                                shown_5.push_str("delegate:");
                                shown_5 += &shown(
                                    world,
                                    &call(world, "os:getpid", Args::default()).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(" ");
                                shown_5 += &shown(world, &own, ' ', "").await?;
                                shown_5.push_str("\n");
                                Val::from(shown_5)
                            },
                            "encode",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
                &world
                    .call(
                        &world
                            .call(
                                &text(""),
                                "join",
                                Args::new([list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 =
                                        Each::of(world, &world.get(&existing, "runs").await?)
                                            .await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let run = thing_8;
                                        all_6.push({
                                            let mut shown_9 = String::new();
                                            shown_9.push_str("run:");
                                            shown_9 += &shown(world, &run, ' ', "").await?;
                                            shown_9.push_str("\n");
                                            Val::from(shown_9)
                                        });
                                    }
                                    all_6
                                })]),
                            )
                            .await?,
                        "encode",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            call(
                world,
                "hermes_cli.update_lock:_compare_and_swap",
                Args::new([
                    world.get(&this, "path").await?,
                    world.get(&existing, "raw").await?,
                    delegated.clone(),
                ]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_lock:UpdateLock._drop_checkout`
fn update_lock_drop_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "_checkout").await?).await? {
            world.set(&this, "_checkout", Val::Bool(false)).await?;
            call(
                world,
                "hermes_cli.update_lock:_release_checkout",
                Args::default(),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:UpdateLock.release`
fn update_lock_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            if world.is_true(&world.get(&this, "_claimed").await?).await? {
                let key = call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "path").await?]),
                )
                .await?;
                let new_2 = op(
                    world,
                    Op::Sub,
                    &world
                        .call(
                            &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                            "get",
                            Args::new([key.clone(), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(
                    world,
                    &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                    &key,
                    new_2,
                )
                .await?;
                if ordered(
                    world,
                    &item(
                        world,
                        &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                        &key,
                    )
                    .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:_CLAIMS").await?,
                            "pop",
                            Args::new([key.clone(), Val::None]),
                        )
                        .await?;
                    call(
                        world,
                        "hermes_cli.update_lock:_release_marker",
                        Args::new([world.get(&this, "path").await?]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not release update marker %s: %s"),
                                world.get(&this, "path").await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_4 = block(async {
            let value_5 = Val::Bool(false);
            world.set(&this, "acquired", value_5.clone()).await?;
            world.set(&this, "_claimed", value_5.clone()).await?;
            world.call(&this, "_drop_checkout", Args::default()).await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:UpdateLock.__enter__`
fn update_lock_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "acquire", Args::default()).await?;
        Ok(this.clone())
    })
}

/// `hermes_cli.update_lock:UpdateLock.__exit__`
fn update_lock_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "release", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:claim_marker_for`
fn claim_marker_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut path = locals.take("path");
        path = {
            let first_1 = path.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.update_lock:update_marker_path",
                    Args::default(),
                )
                .await?
            }
        };
        let body = world
            .call(
                &{
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &pid, ' ', "").await?;
                    shown_2.push_str("\n");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([call(world, "time:time", Args::default()).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("\n");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.update_lock:_identity_line",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("\nstore:");
                    shown_2 += &shown(
                        world,
                        &call(world, "secrets:token_hex", Args::new([Val::Int(16)])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("\n");
                    Val::from(shown_2)
                },
                "encode",
                Args::default(),
            )
            .await?;
        let mut done_3 = block(async {
            world
                .call(
                    &world.get(&path, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_lock:_publish_exclusive",
                        Args::new([path.clone(), body.clone()]),
                    )
                    .await?,
                )
                .await?
                || ((equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.update_lock:_reclaim_dead",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    &text("reclaimed"),
                )
                .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.update_lock:_publish_exclusive",
                                Args::new([path.clone(), body.clone()]),
                            )
                            .await?,
                        )
                        .await?)
            {
                return Ok(Flow::Return(body.clone()));
            }
            let existing = call(
                world,
                "hermes_cli.update_lock:_read_marker",
                Args::new([path.clone()]),
            )
            .await?;
            if !existing.is_none()
                && (equal(world, &world.get(&existing, "pid").await?, &pid).await?)
                && (world.get(&existing, "delegate_pid").await?.is_none())
                && world
                    .is_true(&world.call(&existing, "owner_live", Args::default()).await?)
                    .await?
            {
                return Ok(Flow::Return(world.get(&existing, "raw").await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not claim update marker %s for pid %s: %s"),
                                path.clone(),
                                pid.clone(),
                                exc.clone(),
                            ]),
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
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:withdraw_marker_claim`
fn withdraw_marker_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let mut path = locals.take("path");
        path = {
            let first_1 = path.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.update_lock:update_marker_path",
                    Args::default(),
                )
                .await?
            }
        };
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "hermes_cli.update_lock:marker_mutex",
                Args::new([path.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                if !equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.update_lock:_read_bytes",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    &body,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world.call(&path, "unlink", Args::default()).await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_lock:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not withdraw update marker %s: %s"),
                                path.clone(),
                                exc.clone(),
                            ]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.update_lock:marker_holds`
fn marker_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let mut path = locals.take("path");
        path = {
            let first_1 = path.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.update_lock:update_marker_path",
                    Args::default(),
                )
                .await?
            }
        };
        let mut done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world.call(&path, "read_bytes", Args::default()).await?,
                    &body,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.update_lock:_release_marker`
fn release_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "hermes_cli.update_lock:marker_mutex",
            Args::new([path.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let raw = call(
                world,
                "hermes_cli.update_lock:_read_bytes",
                Args::new([path.clone()]),
            )
            .await?;
            if raw.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.update_lock:_release_decision",
                    Args::new([raw.clone()]),
                )
                .await?,
            )
            .await?;
            let action = part_3;
            let new = part_4;
            if equal(world, &action, &text("delete")).await? {
                let scope_5 = call(
                    world,
                    "hermes_cli.update_lock:suppress",
                    Args::new([world.name("builtins:FileNotFoundError")?]),
                )
                .await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    world.call(&path, "unlink", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            } else if equal(world, &action, &text("rewrite")).await? {
                call(
                    world,
                    "hermes_cli.update_lock:_compare_and_swap",
                    Args::new([path.clone(), raw.clone(), new.clone()]),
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.update_lock:update_marker_path",
        update_marker_path
    ),
    code!(
        "hermes_cli.update_lock:_default_install_root",
        default_install_root
    ),
    code!("hermes_cli.update_lock:_git_common_dir", git_common_dir),
    code!(
        "hermes_cli.update_lock:checkout_lock_path",
        checkout_lock_path
    ),
    code!("hermes_cli.update_lock:_pid_alive", pid_alive),
    code!("hermes_cli.update_lock:_windows_kernel32", windows_kernel32),
    code!(
        "hermes_cli.update_lock:_windows_create_filetime",
        windows_create_filetime
    ),
    code!(
        "hermes_cli.update_lock:_stdlib_create_time",
        stdlib_create_time
    ),
    code!(
        "hermes_cli.update_lock:process_create_time",
        process_create_time
    ),
    code!("hermes_cli.update_lock:_own_create_time", own_create_time),
    code!("hermes_cli.update_lock:_as_ct", as_ct),
    code!("hermes_cli.update_lock:incarnation_live", incarnation_live),
    code!("hermes_cli.update_lock:_real_world", real_world),
    code!("hermes_cli.update_lock:_incarnation", incarnation),
    code!("hermes_cli.update_lock:_identity_live", identity_live),
    code!("hermes_cli.update_lock:_identity_line", identity_line),
    code!("hermes_cli.update_lock:_handoff_pid", handoff_pid),
    code!(
        "hermes_cli.update_lock:_windows_parent_pid",
        windows_parent_pid
    ),
    code!(
        "hermes_cli.update_lock:_stdlib_parent_pid",
        stdlib_parent_pid
    ),
    code!("hermes_cli.update_lock:_is_ancestor_pid", is_ancestor_pid),
    code!("hermes_cli.update_lock:_is_runtime_host", is_runtime_host),
    code!(
        "hermes_cli.update_lock:_runtime_host_below",
        runtime_host_below
    ),
    code!("hermes_cli.update_lock:_Marker.base", marker_base),
    code!("hermes_cli.update_lock:_Marker.run", marker_run),
    code!("hermes_cli.update_lock:_Marker.age", marker_age),
    code!(
        "hermes_cli.update_lock:_Marker.owner_live",
        marker_owner_live
    ),
    code!(
        "hermes_cli.update_lock:_Marker.delegate_live",
        marker_delegate_live
    ),
    code!("hermes_cli.update_lock:_Marker.live_pid", marker_live_pid),
    code!("hermes_cli.update_lock:_Marker.canonical", marker_canonical),
    code!("hermes_cli.update_lock:_bounded_int", bounded_int),
    code!("hermes_cli.update_lock:_parse_marker", parse_marker),
    code!("hermes_cli.update_lock:judge_marker", judge_marker),
    code!("hermes_cli.update_lock:_release_decision", release_decision),
    code!("hermes_cli.update_lock:_read_bytes", read_bytes),
    code!("hermes_cli.update_lock:_read_marker", read_marker),
    code!("hermes_cli.update_lock:_tmp_sibling", tmp_sibling),
    code!("hermes_cli.update_lock:_tmp_writer_gone", tmp_writer_gone),
    code!(
        "hermes_cli.update_lock:_sweep_dead_tmp_siblings",
        sweep_dead_tmp_siblings
    ),
    code!(
        "hermes_cli.update_lock:marker_mutex_path",
        marker_mutex_path
    ),
    code!(
        "hermes_cli.update_lock:_windows_open_exclusive",
        windows_open_exclusive
    ),
    code!("hermes_cli.update_lock:_windows_close", windows_close),
    code!("hermes_cli.update_lock:_mutex_acquire", mutex_acquire),
    code!("hermes_cli.update_lock:marker_mutex", marker_mutex),
    code!("hermes_cli.update_lock:_compare_and_swap", compare_and_swap),
    code!("hermes_cli.update_lock:_live_partners", live_partners),
    code!("hermes_cli.update_lock:read_live_update", read_live_update),
    code!("hermes_cli.update_lock:_reclaim_dead", reclaim_dead),
    code!(
        "hermes_cli.update_lock:legacy_profile_claims",
        legacy_profile_claims
    ),
    code!("hermes_cli.update_lock:describe_holder", describe_holder),
    code!("hermes_cli.update_lock:_try_lock", try_lock),
    code!("hermes_cli.update_lock:_try_shared_lock", try_shared_lock),
    code!("hermes_cli.update_lock:_lock_bytes", lock_bytes),
    code!("hermes_cli.update_lock:_unlock", unlock),
    code!("hermes_cli.update_lock:_take_lease", take_lease),
    code!(
        "hermes_cli.update_lock:_inherited_lock_fd",
        inherited_lock_fd
    ),
    code!("hermes_cli.update_lock:_lock_holder", lock_holder),
    code!("hermes_cli.update_lock:_open_lock_file", open_lock_file),
    code!("hermes_cli.update_lock:_acquire_checkout", acquire_checkout),
    code!(
        "hermes_cli.update_lock:_lock_with_contention_wait",
        lock_with_contention_wait
    ),
    code!(
        "hermes_cli.update_lock:_held_by_our_windows_ancestor",
        held_by_our_windows_ancestor
    ),
    code!("hermes_cli.update_lock:_release_checkout", release_checkout),
    code!(
        "hermes_cli.update_lock:checkout_lock_fds",
        checkout_lock_fds
    ),
    code!(
        "hermes_cli.update_lock:custody_spawn_kwargs",
        custody_spawn_kwargs
    ),
    code!(
        "hermes_cli.update_lock:bind_child_to_update_tree",
        bind_child_to_update_tree
    ),
    code!(
        "hermes_cli.update_lock:resume_suspended_child",
        resume_suspended_child
    ),
    code!(
        "hermes_cli.update_lock:_bind_to_kill_on_close_job",
        bind_to_kill_on_close_job
    ),
    code!("hermes_cli.update_lock:assign_to_job", assign_to_job),
    code!("hermes_cli.update_lock:update_tree_job", update_tree_job),
    code!("hermes_cli.update_lock:call_relaunched", call_relaunched),
    code!(
        "hermes_cli.update_lock:holds_checkout_lock",
        holds_checkout_lock
    ),
    code!(
        "hermes_cli.update_lock:update_in_progress",
        update_in_progress
    ),
    code!(
        "hermes_cli.update_lock:checkout_lock_held",
        checkout_lock_held
    ),
    code!(
        "hermes_cli.update_lock:_publish_exclusive",
        publish_exclusive
    ),
    code!(
        "hermes_cli.update_lock:_marker_unwritable",
        marker_unwritable
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.__init__",
        update_lock_init
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.acquire",
        update_lock_acquire
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.acquire_checkout",
        update_lock_acquire_checkout
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock._claim_marker",
        update_lock_claim_marker
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock._checkout_held_elsewhere",
        update_lock_checkout_held_elsewhere
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock._is_partner",
        update_lock_is_partner
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock._adopt_or_refuse",
        update_lock_adopt_or_refuse
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock._drop_checkout",
        update_lock_drop_checkout
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.release",
        update_lock_release
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.__enter__",
        update_lock_enter
    ),
    code!(
        "hermes_cli.update_lock:UpdateLock.__exit__",
        update_lock_exit
    ),
    code!("hermes_cli.update_lock:claim_marker_for", claim_marker_for),
    code!(
        "hermes_cli.update_lock:withdraw_marker_claim",
        withdraw_marker_claim
    ),
    code!("hermes_cli.update_lock:marker_holds", marker_holds),
    code!("hermes_cli.update_lock:_release_marker", release_marker),
];
