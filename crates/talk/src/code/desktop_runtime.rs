//! `bots.desktop.runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.desktop.runtime:_noop_reap_in_background`
fn noop_reap_in_background(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `bots.desktop.runtime:installable`
fn installable(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if call(
            world,
            "bots.desktop.runtime:package_manager",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = call(world, "bots.desktop.runtime:is_root", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    !call(world, "shutil:which", Args::new([text("sudo")]))
                        .await?
                        .is_none(),
                )
            }
        })
    })
}

/// `bots.desktop.runtime:DesktopStatus.as_dict`
fn desktop_status_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:dict",
            Args::new([world.get(&this, "__dict__").await?]),
        )
        .await
    })
}

/// `bots.desktop.runtime:_recorded_launcher_pid`
fn recorded_launcher_pid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_2, part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &{
                        let first_1 = call(
                            world,
                            "bots.desktop.runtime:_read",
                            Args::new([op(
                                world,
                                Op::Div,
                                &call(world, "bots.desktop.runtime:state_dir", Args::default())
                                    .await?,
                                &text("launcher.pid"),
                            )
                            .await?]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "partition",
                    Args::new([text(" ")]),
                )
                .await?,
        )
        .await?;
        let pid_s = part_2;
        let _unused = part_3;
        let born_s = part_4;
        Ok(
            if world
                .is_true(&world.call(&pid_s, "isdigit", Args::default()).await?)
                .await?
                && world.is_true(&born_s).await?
            {
                call(world, "builtins:int", Args::new([pid_s.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `bots.desktop.runtime:_x_socket_bound`
fn x_socket_bound(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let num = locals.take("num");
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = world
                .call(
                    &world
                        .call(
                            &world.look_up("bots.desktop.runtime:_X_UNIX_TABLE").await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "splitlines",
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
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &lines).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let line = thing_6;
                if !(world
                    .is_true(&world.call(&line, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                if (equal(
                    world,
                    &world
                        .call(
                            &item(
                                world,
                                &world.call(&line, "split", Args::default()).await?,
                                &Val::Int(-1),
                            )
                            .await?,
                            "lstrip",
                            Args::new([text("@")]),
                        )
                        .await?,
                    &{
                        let mut shown_7 = String::new();
                        shown_7.push_str("/tmp/.X11-unix/X");
                        shown_7 += &shown(world, &num, ' ', "").await?;
                        Val::from(shown_7)
                    },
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

/// `bots.desktop.runtime:_display_in_use`
fn display_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let num = locals.take("num");
        let pid = call(
            world,
            "bots.desktop.runtime:_x_lock_pid",
            Args::new([num.clone()]),
        )
        .await?;
        Ok({
            let first_1 = {
                let first_2 = Val::Bool(!pid.is_none());
                if world.is_true(&first_2).await? {
                    call(
                        world,
                        "bots.desktop.runtime:_pid_alive",
                        Args::new([pid.clone()]),
                    )
                    .await?
                } else {
                    first_2
                }
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "bots.desktop.runtime:_x_socket_bound",
                    Args::new([num.clone()]),
                )
                .await?
            }
        })
    })
}

/// `bots.desktop.runtime:_flocked`
fn flocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let fcntl = world.look_up("fcntl").await?;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([path.clone(), text("a+")]).with("encoding", text("utf-8")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let fh = entered_3;
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        world.call(&fh, "fileno", Args::default()).await?,
                        world.get(&fcntl, "LOCK_EX").await?,
                    ]),
                )
                .await?;
            let done_4 = block(async {
                locals.give(fh.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_5 = block(async {
                world
                    .call(
                        &fcntl,
                        "flock",
                        Args::new([
                            world.call(&fh, "fileno", Args::default()).await?,
                            world.get(&fcntl, "LOCK_UN").await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_5 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_4? {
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

/// `bots.desktop.runtime:_pick_display`
fn pick_display(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded = call(
            world,
            "bots.desktop.runtime:_read",
            Args::new([op(
                world,
                Op::Div,
                &call(world, "bots.desktop.runtime:state_dir", Args::default()).await?,
                &text("display"),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&recorded).await?
            && world
                .is_true(&world.call(&recorded, "isdigit", Args::default()).await?)
                .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "bots.desktop.runtime:_display_in_use",
                        Args::new([
                            call(world, "builtins:int", Args::new([recorded.clone()])).await?
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return call(world, "builtins:int", Args::new([recorded.clone()])).await;
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    world.look_up("bots.desktop.runtime:_DISPLAY_MIN").await?,
                    op(
                        world,
                        Op::Add,
                        &world.look_up("bots.desktop.runtime:_DISPLAY_MAX").await?,
                        &Val::Int(1),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let num = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "bots.desktop.runtime:_display_in_use",
                        Args::new([num.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(num.clone());
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([text("no free X display number in the Bot Desktop band")]),
            )
            .await?,
        )
        .await);
    })
}

/// `bots.desktop.runtime:desktop_env`
fn desktop_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_env = locals.take("base_env");
        let sandbox_host = world.look_up("bots.desktop.sandbox_host").await?;
        let env = call(
            world,
            "builtins:dict",
            Args::new([if base_env.is_none() {
                world.look_up("os:environ").await?
            } else {
                base_env.clone()
            }]),
        )
        .await?;
        let published = call(
            world,
            "bots.desktop.runtime:host_published_env",
            Args::default(),
        )
        .await?;
        if world.is_true(&published).await? {
            call(
                world,
                "bots.desktop.runtime:touch_activity",
                Args::default(),
            )
            .await?;
            world
                .call(&env, "update", Args::new([published.clone()]))
                .await?;
            world
                .call(&env, "pop", Args::new([text("WAYLAND_DISPLAY"), Val::None]))
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&sandbox_host, "_read_marker", Args::default())
                    .await?,
            )
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    text("DISPLAY"),
                    text("XAUTHORITY"),
                    text("DBUS_SESSION_BUS_ADDRESS"),
                    text("WAYLAND_DISPLAY"),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                world
                    .call(&env, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
            if world
                .is_true(&call(world, "bots.desktop.runtime:is_running", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "bots.desktop.runtime:touch_activity",
                    Args::default(),
                )
                .await?;
            }
        }
        Ok(env.clone())
    })
}

/// `bots.desktop.runtime:host_published_env`
fn host_published_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sandbox_host = world.look_up("bots.desktop.sandbox_host").await?;
        if world
            .is_true(
                &world
                    .call(&sandbox_host, "_read_marker", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(NewDict::default().done());
        }
        call(world, "bots.desktop.runtime:published_env", Args::default()).await
    })
}

/// `bots.desktop.runtime:ensure_started_for_tool`
fn ensure_started_for_tool(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .call(
                        &call(world, "bots.desktop.runtime:published_env", Args::default()).await?,
                        "get",
                        Args::new([text("DISPLAY")]),
                    )
                    .await?,
            )
            .await?
        {
            call(
                world,
                "bots.desktop.runtime:touch_activity",
                Args::default(),
            )
            .await?;
            return Ok(Val::None);
        }
        let where_ = world
            .call(
                &world.look_up("bots.desktop.runtime:placement").await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "REFUSED",
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut exc = Val::None;
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "TERMINAL",
                )
                .await?,
        )
        .await?
        {
            let mut done_1 = block(async {
                call(world, "bots.desktop.runtime:start", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("bots.desktop.runtime:logger").await?,
                                "info",
                                Args::new([
                                    text("Bot Desktop sandbox start deferred to the tool: %s"),
                                    exc.clone(),
                                ]),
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
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "bots.desktop.runtime:_should_auto_start",
                    Args::new([world.look_up("os:environ").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            call(world, "bots.desktop.runtime:start", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("bots.desktop.runtime:logger").await?,
                            "info",
                            Args::new([text("Bot Desktop auto-start skipped: %s"), exc.clone()]),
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

/// `bots.desktop.runtime:tool_placement`
fn tool_placement(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = world
            .call(
                &world.look_up("bots.desktop.runtime:placement").await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "REFUSED",
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([world.get(&where_, "reason").await?]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "GATEWAY",
                )
                .await?,
        )
        .await?
        {
            return world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "GATEWAY",
                )
                .await;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "bots.desktop.runtime:sandbox_screen_running",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &call(world, "bots.desktop.runtime:published_env", Args::default())
                                .await?,
                            "get",
                            Args::new([text("DISPLAY")]),
                        )
                        .await?,
                )
                .await?)
        {
            call(world, "bots.desktop.runtime:start", Args::default()).await?;
        }
        world
            .get(
                &world.look_up("bots.desktop.runtime:placement").await?,
                "TERMINAL",
            )
            .await
    })
}

/// `bots.desktop.runtime:_should_auto_start`
fn should_auto_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if !(world
            .is_true(
                &call(
                    world,
                    "bots.desktop.runtime:is_supported_host",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(&env, "get", Args::new([text("DISPLAY")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&env, "get", Args::new([text("WAYLAND_DISPLAY")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "bots.desktop.runtime:missing_binaries",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let cfg = {
            let first_1 = world
                .call(
                    &world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("bot_desktop")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("auto_start"), Val::Bool(false)]),
                )
                .await?]),
        )
        .await
    })
}

/// `bots.desktop.runtime:touch_activity`
fn touch_activity(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = op(
            world,
            Op::Div,
            &call(world, "bots.desktop.runtime:state_dir", Args::default()).await?,
            &text("activity"),
        )
        .await?;
        let mut done_1 = block(async {
            world.call(&path, "touch", Args::default()).await?;
            call(world, "os:utime", Args::new([path.clone(), Val::None])).await?;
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

/// `bots.desktop.runtime:in_sandbox`
fn in_sandbox(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .get(
                        &world
                            .call(
                                &world.look_up("bots.desktop.runtime:placement").await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        "where",
                    )
                    .await?,
                &world
                    .get(
                        &world.look_up("bots.desktop.runtime:placement").await?,
                        "TERMINAL",
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `bots.desktop.runtime:open_rfb_stream`
fn open_rfb_stream(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sandbox_host = world.look_up("bots.desktop.sandbox_host").await?;
        let env = call(
            world,
            "bots.desktop.runtime:_owned_sandbox_env",
            Args::default(),
        )
        .await?;
        if env.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("the sandbox hosting this screen is not running")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &sandbox_host,
                "open_rfb_stream",
                Args::new([
                    env.clone(),
                    call(world, "bots.desktop.runtime:_profile_name", Args::default()).await?,
                ]),
            )
            .await
    })
}

/// `bots.desktop.runtime:start`
fn start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wait_seconds = locals.take("wait_seconds");
        let where_ = world
            .call(
                &world.look_up("bots.desktop.runtime:placement").await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "REFUSED",
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([world.get(&where_, "reason").await?]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world.get(&where_, "where").await?,
            &world
                .get(
                    &world.look_up("bots.desktop.runtime:placement").await?,
                    "TERMINAL",
                )
                .await?,
        )
        .await?
        {
            return call(
                world,
                "bots.desktop.runtime:_start_in_sandbox",
                Args::new([wait_seconds.clone()]),
            )
            .await;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "bots.desktop.runtime:is_supported_host",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Bot Desktop runs on Linux gateway hosts only")]),
                )
                .await?,
            )
            .await);
        }
        let missing = call(
            world,
            "bots.desktop.runtime:missing_binaries",
            Args::default(),
        )
        .await?;
        if world.is_true(&missing).await? {
            let need = {
                let mut shown_1 = String::new();
                shown_1.push_str("Bot Desktop needs ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&text(", "), "join", Args::new([missing.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" on the gateway host");
                Val::from(shown_1)
            };
            if call(
                world,
                "bots.desktop.runtime:package_manager",
                Args::default(),
            )
            .await?
            .is_none()
            {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_2 = String::new();
shown_2 += &shown(world, &need, ' ', "").await?;
shown_2.push_str(", and no supported package manager (apt/dnf/pacman) is available to install them. Install TigerVNC (Xvnc) and the Xfce core components with this distro's own tooling.");
Val::from(shown_2) }])).await?).await);
            }
            if !(world
                .is_true(&call(world, "bots.desktop.runtime:installable", Args::default()).await?)
                .await?)
            {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3 += &shown(world, &need, ' ', "").await?;
shown_3.push_str(", and this host cannot install them: the process is unprivileged and there is no sudo. On the published Docker image the packages have to be baked in, so this needs a newer image rather than an install.");
Val::from(shown_3) }])).await?).await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &need, ' ', "").await?;
                        shown_4.push_str(". Install: ");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "bots.desktop.runtime:install_command",
                                Args::default(),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let sd = call(world, "bots.desktop.runtime:state_dir", Args::default()).await?;
        world
            .call(
                &sd,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(world, "os:chmod", Args::new([sd.clone(), Val::Int(448)])).await?;
        let scope_5 = call(
            world,
            "bots.desktop.runtime:_flocked",
            Args::new([op(world, Op::Div, &sd, &text("start.lock")).await?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
if (!call(world, "bots.desktop.runtime:_launcher_pid", Args::default()).await?.is_none()) && world.is_true(&world.call(&call(world, "bots.desktop.runtime:published_env", Args::default()).await?, "get", Args::new([text("DISPLAY")])).await?).await? {
return Ok(Flow::Return(call(world, "bots.desktop.runtime:status", Args::default()).await?));
}
let resources = world.look_up("bots.desktop.resources").await?;
let floor = world.call(&resources, "min_free_mb", Args::default()).await?;
let mem = world.call(&resources, "memory_info", Args::default()).await?;
let mut blocker = Val::None;
if !{ blocker = world.call(&resources, "memory_blocker", Args::new([mem.clone()]).with("need", floor.clone())).await?; blocker.clone() }.is_none() {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([blocker.clone()])).await?).await);
}
if (!world.get(&mem, "available_mb").await?.is_none()) && (ordered(world, &world.get(&mem, "available_mb").await?, &world.call(&resources, "tight_headroom_mb", Args::new([floor.clone()])).await?, std::cmp::Ordering::is_lt).await?) {
world.call(&world.look_up("bots.desktop.runtime:logger").await?, "warning", Args::new([text("Bot Desktop starting with %d MB available; a browser with a few pages open can use most of that."), world.get(&mem, "available_mb").await?])).await?;
}
if call(world, "bots.desktop.runtime:_launcher_pid", Args::default()).await?.is_none() {
call(world, "bots.desktop.runtime:_reap_orphaned_server", Args::new([sd.clone()])).await?;
}
world.call(&world.get(&world.look_up("bots.desktop.runtime:_ALLOC_LOCK").await?, "parent").await?, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(true)).with("mode", Val::Int(448))).await?;
let mut done_7 = block(async {
return Ok(Flow::Return(call(world, "bots.desktop.runtime:_spawn_and_wait", Args::new([sd.clone(), wait_seconds.clone()])).await?));
}).await;
if let Err(error_8) = &done_7 {
let error_8 = error_8.clone();
if takes(world, &error_8, &world.name("builtins:RuntimeError")?).await? {
done_7 = block(async {
world.call(&op(world, Op::Div, &sd, &text("display")).await?, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
return Err(error_8.clone());
}).await;
}
}
match done_7? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.desktop.runtime:_spawn_and_wait`
fn spawn_and_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sd = locals.take("sd");
        let wait_seconds = locals.take("wait_seconds");
        let scope_1 = call(world, "contextlib:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let alloc = entered_3;
            world
                .call(
                    &alloc,
                    "enter_context",
                    Args::new([call(
                        world,
                        "bots.desktop.runtime:_flocked",
                        Args::new([world.look_up("bots.desktop.runtime:_ALLOC_LOCK").await?]),
                    )
                    .await?]),
                )
                .await?;
            let num = call(world, "bots.desktop.runtime:_pick_display", Args::default()).await?;
            world
                .call(
                    &op(world, Op::Div, &sd, &text("display")).await?,
                    "write_text",
                    Args::new([call(world, "builtins:str", Args::new([num.clone()])).await?])
                        .with("encoding", text("utf-8")),
                )
                .await?;
            let env_file = op(world, Op::Div, &sd, &text("env")).await?;
            world
                .call(
                    &env_file,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            let served_profile_child_env = world
                .look_up("terminal_backends.local:served_profile_child_env")
                .await?;
            let child_env = world
                .call(
                    &served_profile_child_env,
                    "__call__",
                    Args::default().with("inherit_credentials", Val::Bool(false)),
                )
                .await?;
            put_item(
                world,
                &child_env,
                &text("HOME"),
                item(world, &child_env, &text("HERMES_REAL_HOME")).await?,
            )
            .await?;
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    text("DISPLAY"),
                    text("XAUTHORITY"),
                    text("WAYLAND_DISPLAY"),
                    text("DBUS_SESSION_BUS_ADDRESS"),
                    text("SESSION_MANAGER"),
                ]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let key = thing_5;
                world
                    .call(&child_env, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
            let installation_command = world
                .look_up("hermes_cli._launchers:installation_command")
                .await?;
            let next_check_in = world
                .look_up("bots.desktop.idle_watch:next_check_in")
                .await?;
            let project_root_str = world
                .look_up("hermes_cli._startup_fast:project_root_str")
                .await?;
            world
                .call(
                    &child_env,
                    "update",
                    Args::new([{
                        let new_6 = NewDict::default();
                        new_6.put(
                            text("HERMES_BD_PROFILE"),
                            call(world, "bots.desktop.runtime:_profile_name", Args::default())
                                .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_DISPLAY_NUM"),
                            call(world, "builtins:str", Args::new([num.clone()])).await?,
                        );
                        new_6.put(
                            text("HERMES_BD_SOCKET"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([op(world, Op::Div, &sd, &text("rfb.sock")).await?]),
                            )
                            .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_XAUTH"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([op(world, Op::Div, &sd, &text("Xauthority")).await?]),
                            )
                            .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_ENV_FILE"),
                            call(world, "builtins:str", Args::new([env_file.clone()])).await?,
                        );
                        new_6.put(
                            text("HERMES_BD_CONFIG_HOME"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([op(world, Op::Div, &sd, &text("xdg")).await?]),
                            )
                            .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_GEOMETRY"),
                            call(world, "bots.desktop.runtime:geometry", Args::default()).await?,
                        );
                        new_6.put(
                            text("HERMES_BD_IDLE_CMD"),
                            call(
                                world,
                                "shlex:join",
                                Args::new([world
                                    .call(
                                        &installation_command,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "bots.desktop.runtime:Path",
                                            Args::new([world
                                                .call(
                                                    &project_root_str,
                                                    "__call__",
                                                    Args::default(),
                                                )
                                                .await?]),
                                        )
                                        .await?])
                                        .with(
                                            "module",
                                            world.get(&next_check_in, "__module__").await?,
                                        ),
                                    )
                                    .await?]),
                            )
                            .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_HOME"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([call(
                                    world,
                                    "bots.desktop.runtime:get_hermes_home",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        new_6.put(
                            text("HERMES_BD_IDLE_FIRST_DELAY"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(
                                        &next_check_in,
                                        "__call__",
                                        Args::new([
                                            call(
                                                world,
                                                "bots.desktop.runtime:idle_stop_seconds",
                                                Args::default(),
                                            )
                                            .await?,
                                            Val::Float(0.0),
                                        ]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        );
                        new_6.done()
                    }]),
                )
                .await?;
            let dock_exec_line = world
                .look_up("browser.desktop_profile:dock_exec_line")
                .await?;
            let dock_launch = world.look_up("browser.desktop_profile:dock_launch").await?;
            let mut browser = Val::None;
            if !{
                browser = world
                    .call(&dock_launch, "__call__", Args::default())
                    .await?;
                browser.clone()
            }
            .is_none()
            {
                put_item(
                    world,
                    &child_env,
                    &text("HERMES_BD_BROWSER_EXEC"),
                    item(world, &browser, &Val::Int(0)).await?,
                )
                .await?;
                put_item(
                    world,
                    &child_env,
                    &text("HERMES_BD_BROWSER_EXEC_LINE"),
                    world
                        .call(
                            &dock_exec_line,
                            "__call__",
                            Args::default().all(&browser, world).await?,
                        )
                        .await?,
                )
                .await?;
            }
            world
                .call(
                    &op(world, Op::Div, &sd, &text("launcher.log")).await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            let log = call(
                world,
                "builtins:open",
                Args::new([
                    op(world, Op::Div, &sd, &text("launcher.log")).await?,
                    text("wb"),
                ]),
            )
            .await?;
            let proc = call(
                world,
                "subprocess:Popen",
                Args::new([list(vec![
                    text("bash"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.look_up("bots.desktop.runtime:_LAUNCHER").await?]),
                    )
                    .await?,
                ])])
                .with("env", child_env.clone())
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("stdout", log.clone())
                .with("stderr", log.clone())
                .with("start_new_session", Val::Bool(true))
                .with("close_fds", Val::Bool(true)),
            )
            .await?;
            world.call(&log, "close", Args::default()).await?;
            let born = call(
                world,
                "bots.desktop.runtime:_create_time",
                Args::new([world.get(&proc, "pid").await?]),
            )
            .await?;
            world
                .call(
                    &op(world, Op::Div, &sd, &text("launcher.pid")).await?,
                    "write_text",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &world.get(&proc, "pid").await?, ' ', "").await?;
                        shown_7.push_str(" ");
                        shown_7 += &shown(
                            world,
                            &if !born.is_none() {
                                born.clone()
                            } else {
                                Val::Int(0)
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }])
                    .with("encoding", text("utf-8")),
                )
                .await?;
            let deadline = op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &wait_seconds,
            )
            .await?;
            let mut tail = Val::None;
            while ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                if !call(
                    world,
                    "bots.desktop.runtime:_x_lock_pid",
                    Args::new([num.clone()]),
                )
                .await?
                .is_none()
                {
                    world.call(&alloc, "close", Args::default()).await?;
                }
                if !world.call(&proc, "poll", Args::default()).await?.is_none() {
                    tail = world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(
                                        &op(world, Op::Div, &sd, &text("launcher.log")).await?,
                                        "read_bytes",
                                        Args::default(),
                                    )
                                    .await?,
                                &slice(world, Val::Int(-2000), Val::None, Val::None).await?,
                            )
                            .await?,
                            "decode",
                            Args::new([text("utf-8"), text("replace")]),
                        )
                        .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("Bot Desktop launcher exited with ");
                                shown_8 +=
                                    &shown(world, &world.get(&proc, "returncode").await?, ' ', "")
                                        .await?;
                                shown_8.push_str(":\n");
                                shown_8 += &shown(world, &tail, ' ', "").await?;
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world
                    .is_true(&world.call(&env_file, "exists", Args::default()).await?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &op(world, Op::Div, &sd, &text("rfb.sock")).await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &world.look_up("bots.desktop.runtime:logger").await?,
                            "info",
                            Args::new([
                                text("Bot Desktop for profile %s up on :%s"),
                                call(world, "bots.desktop.runtime:_profile_name", Args::default())
                                    .await?,
                                num.clone(),
                            ]),
                        )
                        .await?;
                    call(
                        world,
                        "bots.desktop.runtime:touch_activity",
                        Args::default(),
                    )
                    .await?;
                    call(
                        world,
                        "bots.desktop.runtime:reap_in_background",
                        Args::new([proc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(
                        call(world, "bots.desktop.runtime:status", Args::default()).await?,
                    ));
                }
                call(world, "time:sleep", Args::new([Val::Float(0.1)])).await?;
            }
            call(
                world,
                "bots.desktop.runtime:_kill_group_then_wait",
                Args::new([
                    world.get(&proc, "pid").await?,
                    world.get(&proc, "pid").await?,
                ]),
            )
            .await?;
            world.call(&proc, "wait", Args::default()).await?;
            let mut each_9 = Each::of(
                world,
                &Val::tuple([text("launcher.pid"), text("env"), text("rfb.sock")]),
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let name = thing_10;
                world
                    .call(
                        &op(world, Op::Div, &sd, &name).await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("Bot Desktop did not publish its display within ");
                        shown_11 += &shown(world, &wait_seconds, ' ', ".0f").await?;
                        shown_11.push_str("s (see ");
                        shown_11 += &shown(
                            world,
                            &op(world, Op::Div, &sd, &text("launcher.log")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str(")");
                        Val::from(shown_11)
                    }]),
                )
                .await?,
            )
            .await);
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

/// `bots.desktop.runtime:_start_in_sandbox`
fn start_in_sandbox(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wait_seconds = locals.take("wait_seconds");
        let sandbox_host = world.look_up("bots.desktop.sandbox_host").await?;
        let env = call(
            world,
            "bots.desktop.runtime:_sandbox_env",
            Args::default().with("create", Val::Bool(true)),
        )
        .await?;
        if env.is_none() {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("the terminal backend's sandbox could not be started, so there is nowhere to put the screen")])).await?).await);
        }
        let sd = call(world, "bots.desktop.runtime:state_dir", Args::default()).await?;
        world
            .call(
                &sd,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(world, "os:chmod", Args::new([sd.clone(), Val::Int(448)])).await?;
        let mut published = Val::None;
        let scope_1 = call(
            world,
            "bots.desktop.runtime:_flocked",
            Args::new([op(world, Op::Div, &sd, &text("start.lock")).await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let dock_exec_line = world
                .look_up("browser.desktop_profile:dock_exec_line")
                .await?;
            let exe = world
                .call(
                    &sandbox_host,
                    "chromium_executable",
                    Args::new([env.clone()]),
                )
                .await?;
            let browser = if world.is_true(&exe).await? {
                Val::tuple([
                    exe.clone(),
                    world
                        .call(
                            &dock_exec_line,
                            "__call__",
                            Args::new([
                                exe.clone(),
                                world
                                    .call(
                                        &sandbox_host,
                                        "browser_profile_dir",
                                        Args::new([env.clone()]),
                                    )
                                    .await?,
                            ])
                            .with("sandbox_bypass", Val::Bool(true)),
                        )
                        .await?,
                ])
            } else {
                Val::tuple([Val::None, Val::None])
            };
            published = world
                .call(
                    &sandbox_host,
                    "start",
                    Args::new([
                        env.clone(),
                        call(world, "bots.desktop.runtime:_profile_name", Args::default()).await?,
                    ])
                    .with(
                        "geometry",
                        call(world, "bots.desktop.runtime:geometry", Args::default()).await?,
                    )
                    .with(
                        "wait_seconds",
                        call(
                            world,
                            "builtins:max",
                            Args::new([wait_seconds.clone(), Val::Float(20.0)]),
                        )
                        .await?,
                    )
                    .with("browser_exec", item(world, &browser, &Val::Int(0)).await?)
                    .with(
                        "browser_exec_line",
                        item(world, &browser, &Val::Int(1)).await?,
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
        world
            .call(
                &op(world, Op::Div, &sd, &text("env")).await?,
                "write_text",
                Args::new([world
                    .call(
                        &text(""),
                        "join",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(
                                world,
                                &world.call(&published, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let [part_6, part_7] = unpack(world, &thing_5).await?;
                                let k = part_6;
                                let v = part_7;
                                all_3.push({
                                    let mut shown_8 = String::new();
                                    shown_8 += &shown(world, &k, ' ', "").await?;
                                    shown_8.push_str("=");
                                    shown_8 += &shown(world, &v, ' ', "").await?;
                                    shown_8.push_str("\n");
                                    Val::from(shown_8)
                                });
                            }
                            all_3
                        })]),
                    )
                    .await?])
                .with("encoding", text("utf-8")),
            )
            .await?;
        call(
            world,
            "bots.desktop.runtime:touch_activity",
            Args::default(),
        )
        .await?;
        call(world, "bots.desktop.runtime:status", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "bots.desktop.runtime:_noop_reap_in_background",
        noop_reap_in_background
    ),
    code!("bots.desktop.runtime:installable", installable),
    code!(
        "bots.desktop.runtime:DesktopStatus.as_dict",
        desktop_status_as_dict
    ),
    code!(
        "bots.desktop.runtime:_recorded_launcher_pid",
        recorded_launcher_pid
    ),
    code!("bots.desktop.runtime:_x_socket_bound", x_socket_bound),
    code!("bots.desktop.runtime:_display_in_use", display_in_use),
    code!("bots.desktop.runtime:_flocked", flocked),
    code!("bots.desktop.runtime:_pick_display", pick_display),
    code!("bots.desktop.runtime:desktop_env", desktop_env),
    code!(
        "bots.desktop.runtime:host_published_env",
        host_published_env
    ),
    code!(
        "bots.desktop.runtime:ensure_started_for_tool",
        ensure_started_for_tool
    ),
    code!("bots.desktop.runtime:tool_placement", tool_placement),
    code!("bots.desktop.runtime:_should_auto_start", should_auto_start),
    code!("bots.desktop.runtime:touch_activity", touch_activity),
    code!("bots.desktop.runtime:in_sandbox", in_sandbox),
    code!("bots.desktop.runtime:open_rfb_stream", open_rfb_stream),
    code!("bots.desktop.runtime:start", start),
    code!("bots.desktop.runtime:_spawn_and_wait", spawn_and_wait),
    code!("bots.desktop.runtime:_start_in_sandbox", start_in_sandbox),
];
