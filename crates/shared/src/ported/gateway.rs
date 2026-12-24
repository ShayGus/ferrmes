//! `hermes_cli.gateway` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway:GatewayRuntimeSnapshot.running`
fn gateway_runtime_snapshot_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = world.get(&this, "service_running").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "gateway_pids").await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway:GatewayRuntimeSnapshot.has_process_service_mismatch`
fn gateway_runtime_snapshot_has_process_service_mismatch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_2 = world.get(&this, "service_installed").await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world.get(&this, "running").await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !(world
                                .is_true(&world.get(&this, "service_running").await?)
                                .await?),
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

/// `hermes_cli.gateway:_get_service_pids`
fn get_service_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let all_profiles = locals.take("all_profiles");
        let pids = call(world, "builtins:set", Args::default()).await?;
        let mut result = Val::None;
        let mut line = Val::None;
        let mut parts = Val::None;
        let mut pid = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let pattern = if world.is_true(&all_profiles).await? {
                text("hermes-gateway*")
            } else {
                call(
                    world,
                    "hermes_cli.gateway:get_service_name",
                    Args::default(),
                )
                .await?
            };
            let mut svc = Val::None;
            let mut show = Val::None;
            let mut each_1 = Each::of(
                world,
                &list(vec![
                    list(vec![text("systemctl"), text("--user")]),
                    list(vec![text("systemctl")]),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let scope_args = thing_2;
                let mut done_3 = block(async {
                    result = call(
                        world,
                        "subprocess:run",
                        Args::new([op(
                            world,
                            Op::Add,
                            &scope_args,
                            &list(vec![
                                text("list-units"),
                                pattern.clone(),
                                text("--plain"),
                                text("--no-legend"),
                                text("--no-pager"),
                            ]),
                        )
                        .await?])
                        .with("timeout", Val::Int(5))
                        .all_named(
                            &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                            world,
                        )
                        .await?
                        .with("check", Val::Bool(false)),
                    )
                    .await?;
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.get(&result, "stdout").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        line = thing_5;
                        parts = world.call(&line, "split", Args::default()).await?;
                        if !world.is_true(&parts).await?
                            || !(world
                                .is_true(
                                    &world
                                        .call(
                                            &item(world, &parts, &Val::Int(0)).await?,
                                            "endswith",
                                            Args::new([text(".service")]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        svc = item(world, &parts, &Val::Int(0)).await?;
                        let mut done_6 = block(async {
                            show = call(
                                world,
                                "subprocess:run",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &scope_args,
                                    &list(vec![
                                        text("show"),
                                        svc.clone(),
                                        text("--property=MainPID"),
                                        text("--value"),
                                    ]),
                                )
                                .await?])
                                .with("timeout", Val::Int(5))
                                .all_named(
                                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                                    world,
                                )
                                .await?
                                .with("check", Val::Bool(false)),
                            )
                            .await?;
                            pid = call(
                                world,
                                "builtins:int",
                                Args::new([world
                                    .call(
                                        &world.get(&show, "stdout").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?;
                            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?
                            {
                                world.call(&pids, "add", Args::new([pid.clone()])).await?;
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_7) = &done_6 {
                            let error_7 = error_7.clone();
                            if takes(
                                world,
                                &error_7,
                                &Val::tuple([
                                    world.name("builtins:ValueError")?,
                                    world.look_up("subprocess:TimeoutExpired").await?,
                                ]),
                            )
                            .await?
                            {
                                done_6 = block(async { Ok(Flow::Next) }).await;
                            }
                        }
                        match done_6? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Break => break,
                            Flow::Continue => continue,
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_3 {
                    let error_8 = error_8.clone();
                    if takes(
                        world,
                        &error_8,
                        &Val::tuple([
                            world.name("builtins:FileNotFoundError")?,
                            world.look_up("subprocess:TimeoutExpired").await?,
                        ]),
                    )
                    .await?
                    {
                        done_3 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
            .await?
        {
            let labels = set(
                world,
                vec![
                    call(
                        world,
                        "hermes_cli.gateway:get_launchd_label",
                        Args::default(),
                    )
                    .await?,
                ],
            )
            .await?;
            if world.is_true(&all_profiles).await? {
                world
                    .call(
                        &labels,
                        "update",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:launchd_gateway_labels_for_install",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?;
            }
            let mut _domain = Val::None;
            let mut each_9 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([labels.clone()])).await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let label = thing_10;
                let mut done_11 = block(async {
                    let [part_12, part_13] = unpack(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_locate_launchd_gateway_service",
                            Args::new([label.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    _domain = part_12;
                    pid = part_13;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_11 {
                    let error_14 = error_14.clone();
                    if takes(
                        world,
                        &error_14,
                        &world.look_up("subprocess:TimeoutExpired").await?,
                    )
                    .await?
                    {
                        done_11 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_11? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if !pid.is_none()
                    && (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                {
                    world.call(&pids, "add", Args::new([pid.clone()])).await?;
                }
            }
            if world.is_true(&all_profiles).await? {
                let mut done_15 = block(async {
                    result = call(
                        world,
                        "subprocess:run",
                        Args::new([list(vec![text("launchctl"), text("list")])])
                            .with("timeout", Val::Int(5))
                            .all_named(
                                &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                                world,
                            )
                            .await?
                            .with("check", Val::Bool(false)),
                    )
                    .await?;
                    if equal(
                        world,
                        &world.get(&result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        let mut each_16 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world.get(&result, "stdout").await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "splitlines",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_17) = each_16.next(world).await? {
                            line = thing_17;
                            parts = world.call(&line, "split", Args::default()).await?;
                            if (ordered(
                                world,
                                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                                &Val::Int(3),
                                std::cmp::Ordering::is_ge,
                            )
                            .await?)
                                && world
                                    .is_true(
                                        &world
                                            .call(
                                                &item(world, &parts, &Val::Int(-1)).await?,
                                                "startswith",
                                                Args::new([text("ai.hermes.gateway")]),
                                            )
                                            .await?,
                                    )
                                    .await?
                            {
                                let mut done_18 = block(async {
                                    pid = call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &parts, &Val::Int(0)).await?]),
                                    )
                                    .await?;
                                    if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                        .await?
                                    {
                                        world.call(&pids, "add", Args::new([pid.clone()])).await?;
                                    }
                                    Ok(Flow::Next)
                                })
                                .await;
                                if let Err(error_19) = &done_18 {
                                    let error_19 = error_19.clone();
                                    if takes(world, &error_19, &world.name("builtins:ValueError")?)
                                        .await?
                                    {
                                        done_18 = block(async { Ok(Flow::Next) }).await;
                                    }
                                }
                                match done_18? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    Flow::Break => break,
                                    Flow::Continue => continue,
                                }
                            }
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_20) = &done_15 {
                    let error_20 = error_20.clone();
                    if takes(
                        world,
                        &error_20,
                        &Val::tuple([
                            world.name("builtins:FileNotFoundError")?,
                            world.look_up("subprocess:TimeoutExpired").await?,
                        ]),
                    )
                    .await?
                    {
                        done_15 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_15? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        Ok(pids.clone())
    })
}

/// `hermes_cli.gateway:_get_parent_pid`
fn get_parent_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if ordered(world, &pid, &Val::Int(1), std::cmp::Ordering::is_le).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return({
                let first_2 = world
                    .call(
                        &world
                            .call(&psutil, "Process", Args::new([pid.clone()]))
                            .await?,
                        "ppid",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            } else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?
            || !(world
                .is_true(&call(world, "shutil:which", Args::new([text("ps")])).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut result = Val::None;
        let mut done_4 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("ps"),
                    text("-o"),
                    text("ppid="),
                    text("-p"),
                    call(world, "builtins:str", Args::new([pid.clone()])).await?,
                ])])
                .with("timeout", Val::Int(5))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?
                .with("check", Val::Bool(false)),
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
                    world.name("builtins:FileNotFoundError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let raw = world
            .call(
                &world.get(&result, "stdout").await?,
                "strip",
                Args::default(),
            )
            .await?;
        if (!equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?)
            || !world.is_true(&raw).await?
        {
            return Ok(Val::None);
        }
        let mut parent_pid = Val::None;
        let mut done_6 = block(async {
            parent_pid = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(
                        &item(
                            world,
                            &world.call(&raw, "splitlines", Args::default()).await?,
                            &Val::Int(-1),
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
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:ValueError")?).await? {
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
        Ok(
            if ordered(world, &parent_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                parent_pid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway:_is_pid_ancestor_of_current_process`
fn is_pid_ancestor_of_current_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_pid = locals.take("target_pid");
        if ordered(world, &target_pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        let mut pid = call(world, "os:getpid", Args::default()).await?;
        let seen = call(world, "builtins:set", Args::default()).await?;
        while world.is_true(&pid).await? && (!contains(world, &seen, &pid).await?) {
            if equal(world, &pid, &target_pid).await? {
                return Ok(Val::Bool(true));
            }
            world.call(&seen, "add", Args::new([pid.clone()])).await?;
            pid = {
                let first_1 = call(
                    world,
                    "hermes_cli.gateway:_get_parent_pid",
                    Args::new([pid.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            };
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway:_request_gateway_self_restart`
fn request_gateway_self_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("signal").await?, text("SIGUSR1")]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_is_pid_ancestor_of_current_process",
                        Args::new([pid.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            call(
                world,
                "os:kill",
                Args::new([pid.clone(), world.look_up("signal:SIGUSR1").await?]),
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
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_graceful_restart_via_sigusr1`
fn graceful_restart_via_sigusr1(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let drain_timeout = locals.take("drain_timeout");
        let on_progress = locals.take("on_progress");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("signal").await?, text("SIGUSR1")]),
                )
                .await?,
            )
            .await?)
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            call(
                world,
                "os:kill",
                Args::new([pid.clone(), world.look_up("signal:SIGUSR1").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ProcessLookupError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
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
            "hermes_cli.gateway:_wait_for_pid_exit",
            Args::new([
                pid.clone(),
                call(
                    world,
                    "builtins:max",
                    Args::new([drain_timeout.clone(), Val::Float(1.0)]),
                )
                .await?,
            ])
            .with("on_progress", on_progress.clone()),
        )
        .await
    })
}

/// `hermes_cli.gateway:_wait_for_pid_exit`
fn wait_for_pid_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.shared("pid");
        let timeout = locals.take("timeout");
        let on_progress = locals.shared("on_progress");
        if ordered(world, &pid.get(), &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(true));
        }
        let pid_exists = Shared::of(world.look_up("gateway.status:_pid_exists").await?);
        let polled = Shared::of(Val::Bool(false));
        let exited = world.closure(
            "hermes_cli.gateway:_wait_for_pid_exit.<locals>._exited",
            &[],
            wait_for_pid_exit_exited,
            vec![],
            &[
                ("_pid_exists", &pid_exists),
                ("on_progress", &on_progress),
                ("pid", &pid),
                ("polled", &polled),
            ],
        );
        call(
            world,
            "hermes_cli.gateway:poll_until",
            Args::new([exited.clone(), timeout.clone(), Val::Float(0.5)]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_wait_for_pid_exit.<locals>._exited`
fn wait_for_pid_exit_exited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid_exists = locals.shared("_pid_exists");
        let on_progress = locals.shared("on_progress");
        let pid = locals.shared("pid");
        let polled = locals.shared("polled");
        if world.is_true(&polled.get()).await? && !on_progress.get().is_none() {
            world
                .call(&on_progress.get(), "__call__", Args::default())
                .await?;
        }
        polled.set(Val::Bool(true));
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&pid_exists.get(), "__call__", Args::new([pid.get()]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.gateway:_probe_loop_tick_socket`
fn probe_loop_tick_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let mut path = Val::None;
        let mut done_1 = block(async {
            let get_loop_tick_socket_path = world
                .look_up("gateway.shutdown_watchdog:get_loop_tick_socket_path")
                .await?;
            path = world
                .call(
                    &get_loop_tick_socket_path,
                    "__call__",
                    Args::new([home.clone(), pid.clone()]),
                )
                .await?;
            if !(world
                .is_true(&world.call(&path, "is_socket", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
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
        call(
            world,
            "hermes_cli.gateway:_ping_loop_tick_witness",
            Args::new([
                world.look_up("socket:AF_UNIX").await?,
                call(world, "builtins:str", Args::new([path.clone()])).await?,
                timeout.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_ping_loop_tick_witness`
fn ping_loop_tick_witness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let family = locals.take("family");
        let address = locals.take("address");
        let timeout = locals.take("timeout");
        let mut sock = Val::None;
        let mut done_1 = block(async {
            sock = call(
                world,
                "socket:socket",
                Args::new([family.clone(), world.look_up("socket:SOCK_STREAM").await?]),
            )
            .await?;
            world
                .call(
                    &sock,
                    "settimeout",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([
                            call(world, "builtins:float", Args::new([timeout.clone()])).await?,
                            Val::Float(0.0),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&sock, "connect", Args::new([address.clone()]))
                .await?;
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world.call(&sock, "recv", Args::new([Val::Int(1)])).await?,
                    &Val::from(vec![49]),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_3 = block(async {
            if !sock.is_none() {
                let scope_4 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    world.call(&sock, "close", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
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

/// `hermes_cli.gateway:_probe_loop_tick_tcp`
fn probe_loop_tick_tcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let port = locals.take("port");
        let timeout = locals.take("timeout");
        let mut port_num = Val::None;
        let mut done_1 = block(async {
            port_num = call(world, "builtins:int", Args::new([port.clone()])).await?;
            if (ordered(world, &port_num, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || (ordered(
                    world,
                    &port_num,
                    &Val::Int(65_535),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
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
                    world.name("builtins:TypeError")?,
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
        call(
            world,
            "hermes_cli.gateway:_ping_loop_tick_witness",
            Args::new([
                world.look_up("socket:AF_INET").await?,
                Val::tuple([text("127.0.0.1"), port_num.clone()]),
                timeout.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_probe_loop_tick_socket_sustained`
fn probe_loop_tick_socket_sustained(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let strikes = locals.take("strikes");
        let gap_s = locals.take("gap_s");
        let tcp_port = locals.take("tcp_port");
        let total = call(
            world,
            "builtins:max",
            Args::new([
                call(world, "builtins:int", Args::new([strikes.clone()])).await?,
                Val::Int(0),
            ]),
        )
        .await?;
        let mut result = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([total.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attempt = thing_2;
            if !tcp_port.is_none() {
                result = call(
                    world,
                    "hermes_cli.gateway:_probe_loop_tick_tcp",
                    Args::new([tcp_port.clone()]).with("timeout", timeout.clone()),
                )
                .await?;
            } else {
                result = call(
                    world,
                    "hermes_cli.gateway:_probe_loop_tick_socket",
                    Args::new([pid.clone(), home.clone()]).with("timeout", timeout.clone()),
                )
                .await?;
            }
            if matches!(result.clone(), Val::Bool(true)) {
                return Ok(Val::Bool(true));
            }
            if result.is_none() {
                return Ok(Val::None);
            }
            if (ordered(
                world,
                &attempt,
                &op(world, Op::Sub, &total, &Val::Int(1)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (ordered(world, &gap_s, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                call(world, "time:sleep", Args::new([gap_s.clone()])).await?;
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway:probe_gateway_loop_liveness`
fn probe_gateway_loop_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let stale_after = locals.take("stale_after");
        let home = locals.take("home");
        let tick_timeout = locals.take("tick_timeout");
        let tick_strikes = locals.take("tick_strikes");
        let tick_gap_s = locals.take("tick_gap_s");
        let mut stale_budget = Val::None;
        let mut done_1 = block(async {
            stale_budget = call(
                world,
                "builtins:max",
                Args::new([
                    call(world, "builtins:float", Args::new([stale_after.clone()])).await?,
                    Val::Float(0.0),
                ]),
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    stale_budget = world
                        .look_up("hermes_cli.gateway:DEFAULT_LOOP_LIVENESS_STALE_AFTER_S")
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
        let mut mtime = Val::None;
        let mut payload = Val::None;
        let mut heartbeat_pid = Val::None;
        let mut done_3 = block(async {
            let get_loop_heartbeat_path = world
                .look_up("gateway.shutdown_watchdog:get_loop_heartbeat_path")
                .await?;
            let path = world
                .call(
                    &get_loop_heartbeat_path,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            mtime = world
                .get(
                    &world.call(&path, "stat", Args::default()).await?,
                    "st_mtime",
                )
                .await?;
            payload = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            heartbeat_pid = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&payload, "get", Args::new([text("pid"), Val::Int(0)]))
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        world
                            .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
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
        if (ordered(
            world,
            &heartbeat_pid,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?)
            || (ordered(
                world,
                &call(world, "builtins:int", Args::new([pid.clone()])).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
            || (!equal(
                world,
                &heartbeat_pid,
                &call(world, "builtins:int", Args::new([pid.clone()])).await?,
            )
            .await?)
        {
            return world
                .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
                .await;
        }
        let tcp_port = world
            .call(&payload, "get", Args::new([text("loop_tick_tcp_port")]))
            .await?;
        let mut tcp_port_int = Val::None;
        let mut done_5 = block(async {
            tcp_port_int = if !tcp_port.is_none() {
                call(world, "builtins:int", Args::new([tcp_port.clone()])).await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_5 = block(async {
                    tcp_port_int = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut witness = Val::None;
        let mut tick_armed = Val::None;
        if !tcp_port_int.is_none()
            && (ordered(
                world,
                &tcp_port_int,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            witness = call(
                world,
                "hermes_cli.gateway:_probe_loop_tick_tcp",
                Args::new([tcp_port_int.clone()]).with("timeout", tick_timeout.clone()),
            )
            .await?;
            tick_armed = Val::Bool(true);
        } else {
            witness = call(
                world,
                "hermes_cli.gateway:_probe_loop_tick_socket",
                Args::new([pid.clone(), home.clone()]).with("timeout", tick_timeout.clone()),
            )
            .await?;
            tick_armed = world
                .call(
                    &payload,
                    "get",
                    Args::new([
                        text("loop_tick_socket"),
                        world
                            .look_up("hermes_cli.gateway:_LOOP_TICK_ABSENT")
                            .await?,
                    ]),
                )
                .await?;
        }
        if matches!(witness.clone(), Val::Bool(true)) {
            return world.look_up("hermes_cli.gateway:GATEWAY_LOOP_ALIVE").await;
        }
        let age = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &mtime,
        )
        .await?;
        if ordered(world, &age, &stale_budget, std::cmp::Ordering::is_le).await? {
            if matches!(witness.clone(), Val::Bool(false)) {
                return world
                    .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
                    .await;
            }
            return world.look_up("hermes_cli.gateway:GATEWAY_LOOP_ALIVE").await;
        }
        if is_same(
            &tick_armed,
            &world
                .look_up("hermes_cli.gateway:_LOOP_TICK_ABSENT")
                .await?,
        ) {
            return world
                .look_up("hermes_cli.gateway:GATEWAY_LOOP_WEDGED")
                .await;
        }
        if !matches!(tick_armed.clone(), Val::Bool(true)) {
            return world
                .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
                .await;
        }
        if matches!(witness.clone(), Val::Bool(false)) {
            let sustained = call(
                world,
                "hermes_cli.gateway:_probe_loop_tick_socket_sustained",
                Args::new([pid.clone(), home.clone()])
                    .with("timeout", tick_timeout.clone())
                    .with(
                        "strikes",
                        op(world, Op::Sub, &tick_strikes, &Val::Int(1)).await?,
                    )
                    .with("gap_s", tick_gap_s.clone())
                    .with("tcp_port", tcp_port_int.clone()),
            )
            .await?;
            if matches!(sustained.clone(), Val::Bool(false)) {
                return world
                    .look_up("hermes_cli.gateway:GATEWAY_LOOP_WEDGED")
                    .await;
            }
            if matches!(sustained.clone(), Val::Bool(true)) {
                return world.look_up("hermes_cli.gateway:GATEWAY_LOOP_ALIVE").await;
            }
            return world
                .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
                .await;
        }
        world
            .look_up("hermes_cli.gateway:GATEWAY_LOOP_UNKNOWN")
            .await
    })
}

/// `hermes_cli.gateway:_escalate_wedged_gateway`
fn escalate_wedged_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let term_grace = locals.take("term_grace");
        let kill_wait = locals.take("kill_wait");
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let expected_start_time = world
            .call(
                &get_process_start_time,
                "__call__",
                Args::new([pid.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:terminate_pid",
                Args::new([pid.clone()]).with("force", Val::Bool(false)),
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
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gateway:_wait_for_pid_exit",
                            Args::new([pid.clone(), Val::Float(1.0)]),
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
                    "hermes_cli.gateway:_wait_for_pid_exit",
                    Args::new([
                        pid.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                call(world, "builtins:float", Args::new([term_grace.clone()]))
                                    .await?,
                                Val::Float(0.0),
                            ]),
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
        let mut done_3 = block(async {
            call(
                world,
                "hermes_cli.gateway:terminate_pid",
                Args::new([pid.clone()])
                    .with("force", Val::Bool(true))
                    .with("expected_start_time", expected_start_time.clone()),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("⚠ Gateway PID ");
                    shown_4 += &shown(world, &pid, ' ', "").await?;
                    shown_4.push_str(" unresponsive to SIGTERM; sent SIGKILL");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.gateway:_wait_for_pid_exit",
            Args::new([
                pid.clone(),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        call(world, "builtins:float", Args::new([kill_wait.clone()])).await?,
                        Val::Float(0.0),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_get_ancestor_pids`
fn get_ancestor_pids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ancestors = call(world, "builtins:set", Args::default()).await?;
        let mut pid = call(world, "os:getpid", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(64)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            world
                .call(&ancestors, "add", Args::new([pid.clone()]))
                .await?;
            let parent = call(
                world,
                "hermes_cli.gateway:_get_parent_pid",
                Args::new([pid.clone()]),
            )
            .await?;
            if parent.is_none()
                || (ordered(world, &parent, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || (contains(world, &ancestors, &parent).await?)
            {
                break;
            }
            pid = parent.clone();
        }
        Ok(ancestors.clone())
    })
}

/// `hermes_cli.gateway:_append_unique_pid`
fn append_unique_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let pid = locals.take("pid");
        let exclude_pids = locals.take("exclude_pids");
        if world.is_true(&pid).await?
            && (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (!equal(
                world,
                &pid,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
            && (!contains(world, &exclude_pids, &pid).await?)
            && (!contains(world, &pids, &pid).await?)
        {
            world
                .call(&pids, "append", Args::new([pid.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_iter_proc_cmdlines`
fn iter_proc_cmdlines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_pids = locals.take("exclude_pids");
        let my_pid = call(world, "os:getpid", Args::default()).await?;
        let mut f = Val::None;
        let mut cmdline = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "os:listdir", Args::new([text("/proc")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !(world
                .is_true(&world.call(&entry, "isdigit", Args::default()).await?)
                .await?)
            {
                continue;
            }
            let pid = call(world, "builtins:int", Args::new([entry.clone()])).await?;
            if (equal(world, &pid, &my_pid).await?)
                || (contains(world, &exclude_pids, &pid).await?)
            {
                continue;
            }
            let mut done_3 = block(async {
                let scope_4 = call(
                    world,
                    "builtins:open",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("/proc/");
                            shown_6 += &shown(world, &pid, ' ', "").await?;
                            shown_6.push_str("/cmdline");
                            Val::from(shown_6)
                        },
                        text("rb"),
                    ]),
                )
                .await?;
                let entered_7 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    f = entered_7;
                    cmdline = world
                        .call(
                            &world.call(&f, "read", Args::default()).await?,
                            "decode",
                            Args::new([text("utf-8")]).with("errors", text("replace")),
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_3 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:PermissionError")?,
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
            locals
                .give(Val::tuple([
                    pid.clone(),
                    world
                        .call(&cmdline, "replace", Args::new([text("\u{0}"), text(" ")]))
                        .await?,
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_scan_gateway_pids`
fn scan_gateway_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_pids = locals.shared("exclude_pids");
        let all_profiles = locals.shared("all_profiles");
        let include_restart_managers = locals.shared("include_restart_managers");
        exclude_pids.set(
            op(
                world,
                Op::Or,
                &exclude_pids.get(),
                &call(
                    world,
                    "hermes_cli.gateway:_get_ancestor_pids",
                    Args::default(),
                )
                .await?,
            )
            .await?,
        );
        let pids = Shared::of(list(vec![]));
        let looks_like_gateway_command_line = Shared::of(
            world
                .look_up("gateway.status:looks_like_gateway_command_line")
                .await?,
        );
        let looks_like_gateway_runtime_command_line = Shared::of(
            world
                .look_up("gateway.status:looks_like_gateway_runtime_command_line")
                .await?,
        );
        let profile_flag_value =
            Shared::of(world.look_up("gateway.status:profile_flag_value").await?);
        let hermes_home_assignments = Shared::of(
            world
                .look_up("gateway.status:hermes_home_assignments")
                .await?,
        );
        let command_line_names_hermes_home = Shared::of(
            world
                .look_up("gateway.status:command_line_names_hermes_home")
                .await?,
        );
        let hermes_home_for_pid = Shared::of(
            world
                .look_up("hermes_cli.dashboard_procs:_hermes_home_for_pid")
                .await?,
        );
        let normalized_home_for_compare = Shared::of(
            world
                .look_up("hermes_cli.dashboard_procs:_normalized_home_for_compare")
                .await?,
        );
        let pid_is_other_users = Shared::of(
            world
                .look_up("hermes_cli.gateway_migrate_guards:pid_is_other_users")
                .await?,
        );
        let current_home_path = world
            .call(
                &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let current_home = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([current_home_path.clone()]),
            )
            .await?,
        );
        let current_home_lc = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &world
                                .call(&current_home.get(), "lower", Args::default())
                                .await?,
                            "replace",
                            Args::new([text("\\"), text("/")]),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?,
        );
        let current_profile_arg = call(
            world,
            "hermes_cli.gateway:_profile_arg",
            Args::new([current_home.get()]),
        )
        .await?;
        let current_profile_name = Shared::of(if world.is_true(&current_profile_arg).await? {
            item(
                world,
                &world
                    .call(&current_profile_arg, "split", Args::default())
                    .await?,
                &Val::Int(-1),
            )
            .await?
        } else {
            text("")
        });
        let current_profile_name_lc = Shared::of(
            world
                .call(&current_profile_name.get(), "lower", Args::default())
                .await?,
        );
        let current_home_is_native = Shared::of({
            let first_1 = Val::Bool(!world.is_true(&current_profile_name.get()).await?);
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.gateway:_home_owns_bare_service_name",
                    Args::new([current_home_path.clone()]),
                )
                .await?
            } else {
                first_1
            }
        });
        let matches_current_profile = Shared::of(world.closure(
            "hermes_cli.gateway:_scan_gateway_pids.<locals>._matches_current_profile",
            &[],
            scan_gateway_pids_matches_current_profile,
            vec![
                Param {
                    name: "pid",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "command",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("_hermes_home_for_pid", &hermes_home_for_pid),
                ("_normalized_home_for_compare", &normalized_home_for_compare),
                (
                    "command_line_names_hermes_home",
                    &command_line_names_hermes_home,
                ),
                ("current_home", &current_home),
                ("current_home_is_native", &current_home_is_native),
                ("current_home_lc", &current_home_lc),
                ("current_profile_name", &current_profile_name),
                ("current_profile_name_lc", &current_profile_name_lc),
                ("hermes_home_assignments", &hermes_home_assignments),
                ("profile_flag_value", &profile_flag_value),
            ],
        ));
        let consider = world.closure(
            "hermes_cli.gateway:_scan_gateway_pids.<locals>._consider",
            &[],
            scan_gateway_pids_consider,
            vec![
                Param {
                    name: "pid",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "command",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("_matches_current_profile", &matches_current_profile),
                ("all_profiles", &all_profiles),
                ("exclude_pids", &exclude_pids),
                ("include_restart_managers", &include_restart_managers),
                (
                    "looks_like_gateway_command_line",
                    &looks_like_gateway_command_line,
                ),
                (
                    "looks_like_gateway_runtime_command_line",
                    &looks_like_gateway_runtime_command_line,
                ),
                ("pid_is_other_users", &pid_is_other_users),
                ("pids", &pids),
            ],
        );
        let mut done_2 = block(async {
            if world
                .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
                .await?
            {
                let listing = call(
                    world,
                    "hermes_cli.gateway:_windows_process_listing",
                    Args::default(),
                )
                .await?;
                if listing.is_none() {
                    return Ok(Flow::Return(list(vec![])));
                }
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:_iter_windows_list_processes",
                        Args::new([listing.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let pid = part_5;
                    let command = part_6;
                    world
                        .call(
                            &consider,
                            "__call__",
                            Args::new([pid.clone(), command.clone()]),
                        )
                        .await?;
                }
            } else {
                let mut found_via_proc = Val::Bool(false);
                if world
                    .is_true(&call(world, "posixpath:isdir", Args::new([text("/proc")])).await?)
                    .await?
                {
                    let mut done_7 = block(async {
                        let mut each_8 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway:_iter_proc_cmdlines",
                                Args::new([exclude_pids.get()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let [part_10, part_11] = unpack(world, &thing_9).await?;
                            let pid = part_10;
                            let command = part_11;
                            world
                                .call(
                                    &consider,
                                    "__call__",
                                    Args::new([pid.clone(), command.clone()]),
                                )
                                .await?;
                        }
                        found_via_proc = Val::Bool(true);
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_12) = &done_7 {
                        let error_12 = error_12.clone();
                        if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                            done_7 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_7? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                if !world.is_true(&found_via_proc).await? {
                    let result = call(
                        world,
                        "subprocess:run",
                        Args::new([list(vec![
                            text("ps"),
                            text("-Aww"),
                            text("-o"),
                            text("pid=,command="),
                        ])])
                        .with("timeout", Val::Int(10))
                        .all_named(
                            &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                            world,
                        )
                        .await?
                        .with("check", Val::Bool(false)),
                    )
                    .await?;
                    if !equal(
                        world,
                        &world.get(&result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        return Ok(Flow::Return(list(vec![])));
                    }
                    let mut each_13 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "split",
                                Args::new([text("\n")]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let line = thing_14;
                        let parsed = call(
                            world,
                            "hermes_cli.gateway:_parse_ps_line",
                            Args::new([line.clone()]),
                        )
                        .await?;
                        if !parsed.is_none() {
                            world
                                .call(
                                    &consider,
                                    "__call__",
                                    Args::default().all(&parsed, world).await?,
                                )
                                .await?;
                        }
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_2 {
            let error_15 = error_15.clone();
            if takes(
                world,
                &error_15,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([pids.get()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            pids.set(
                call(
                    world,
                    "hermes_cli.gateway:_filter_venv_launcher_stubs",
                    Args::new([pids.get()]),
                )
                .await?,
            );
        }
        Ok(pids.get())
    })
}

/// `hermes_cli.gateway:_scan_gateway_pids.<locals>._matches_current_profile`
fn scan_gateway_pids_matches_current_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let command = locals.take("command");
        let hermes_home_for_pid = locals.shared("_hermes_home_for_pid");
        let normalized_home_for_compare = locals.shared("_normalized_home_for_compare");
        let command_line_names_hermes_home = locals.shared("command_line_names_hermes_home");
        let current_home = locals.shared("current_home");
        let current_home_is_native = locals.shared("current_home_is_native");
        let current_home_lc = locals.shared("current_home_lc");
        let current_profile_name = locals.shared("current_profile_name");
        let current_profile_name_lc = locals.shared("current_profile_name_lc");
        let hermes_home_assignments = locals.shared("hermes_home_assignments");
        let profile_flag_value = locals.shared("profile_flag_value");
        let command_lc = world
            .call(
                &world.call(&command, "lower", Args::default()).await?,
                "replace",
                Args::new([text("\\"), text("/")]),
            )
            .await?;
        if world.is_true(&current_profile_name.get()).await? {
            if equal(
                world,
                &world
                    .call(
                        &profile_flag_value.get(),
                        "__call__",
                        Args::new([command.clone()]),
                    )
                    .await?,
                &current_profile_name_lc.get(),
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
            return world
                .call(
                    &command_line_names_hermes_home.get(),
                    "__call__",
                    Args::new([command_lc.clone(), current_home_lc.get()]),
                )
                .await;
        }
        if !contains(
            world,
            &Val::tuple([Val::None, text("default")]),
            &world
                .call(
                    &profile_flag_value.get(),
                    "__call__",
                    Args::new([command.clone()]),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &hermes_home_assignments.get(),
                        "__call__",
                        Args::new([command_lc.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .call(
                    &command_line_names_hermes_home.get(),
                    "__call__",
                    Args::new([command_lc.clone(), current_home_lc.get()]),
                )
                .await;
        }
        let owner_home = world
            .call(
                &hermes_home_for_pid.get(),
                "__call__",
                Args::new([pid.clone()]),
            )
            .await?;
        if !owner_home.is_none() {
            return Ok(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &normalized_home_for_compare.get(),
                            "__call__",
                            Args::new([owner_home.clone()]),
                        )
                        .await?,
                    &world
                        .call(
                            &normalized_home_for_compare.get(),
                            "__call__",
                            Args::new([current_home.get()]),
                        )
                        .await?,
                )
                .await?,
            ));
        }
        Ok(current_home_is_native.get())
    })
}

/// `hermes_cli.gateway:_scan_gateway_pids.<locals>._consider`
fn scan_gateway_pids_consider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let command = locals.take("command");
        let matches_current_profile = locals.shared("_matches_current_profile");
        let all_profiles = locals.shared("all_profiles");
        let exclude_pids = locals.shared("exclude_pids");
        let include_restart_managers = locals.shared("include_restart_managers");
        let looks_like_gateway_command_line = locals.shared("looks_like_gateway_command_line");
        let looks_like_gateway_runtime_command_line =
            locals.shared("looks_like_gateway_runtime_command_line");
        let pid_is_other_users = locals.shared("pid_is_other_users");
        let pids = locals.shared("pids");
        let matches_runtime = {
            let first_2 = world
                .call(
                    &looks_like_gateway_command_line.get(),
                    "__call__",
                    Args::new([command.clone()]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = include_restart_managers.get();
                    if world.is_true(&first_1).await? {
                        world
                            .call(
                                &looks_like_gateway_runtime_command_line.get(),
                                "__call__",
                                Args::new([command.clone()]),
                            )
                            .await?
                    } else {
                        first_1
                    }
                }
            }
        };
        if world.is_true(&matches_runtime).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &pid_is_other_users.get(),
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                )
                .await?)
            && (world.is_true(&all_profiles.get()).await?
                || world
                    .is_true(
                        &world
                            .call(
                                &matches_current_profile.get(),
                                "__call__",
                                Args::new([pid.clone(), command.clone()]),
                            )
                            .await?,
                    )
                    .await?)
        {
            call(
                world,
                "hermes_cli.gateway:_append_unique_pid",
                Args::new([pids.get(), pid.clone(), exclude_pids.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_parse_ps_line`
fn parse_ps_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let stripped = world.call(&line, "strip", Args::default()).await?;
        if !world.is_true(&stripped).await? || (contains(world, &stripped, &text("grep")).await?) {
            return Ok(Val::None);
        }
        let parts = world
            .call(&stripped, "split", Args::new([Val::None, Val::Int(1)]))
            .await?;
        if equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
        )
        .await?
        {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:ValueError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                return Ok(Flow::Return(Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &parts, &Val::Int(0)).await?]),
                    )
                    .await?,
                    item(world, &parts, &Val::Int(1)).await?,
                ])));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let aux_parts = world.call(&stripped, "split", Args::default()).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([aux_parts.clone()])).await?,
            &Val::Int(10),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &aux_parts, &Val::Int(1)).await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &aux_parts, &Val::Int(1)).await?]),
                )
                .await?,
                world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([item(
                            world,
                            &aux_parts,
                            &slice(world, Val::Int(10), Val::None, Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?,
            ]));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_iter_windows_list_processes`
fn iter_windows_list_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let listing = locals.take("listing");
        let mut current_cmd = text("");
        let mut each_1 = Each::of(
            world,
            &world
                .call(&listing, "split", Args::new([text("\n")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut line = thing_2;
            line = world.call(&line, "strip", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("CommandLine=")]))
                        .await?,
                )
                .await?
            {
                current_cmd = item(
                    world,
                    &line,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([text("CommandLine=")])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
            } else if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("ProcessId=")]))
                        .await?,
                )
                .await?
            {
                let scope_3 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:ValueError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    locals
                        .give(Val::tuple([
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(
                                    world,
                                    &line,
                                    &slice(
                                        world,
                                        call(
                                            world,
                                            "builtins:len",
                                            Args::new([text("ProcessId=")]),
                                        )
                                        .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?]),
                            )
                            .await?,
                            current_cmd.clone(),
                        ]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                current_cmd = text("");
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_windows_process_listing`
fn windows_process_listing(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bounded_probe_run = world
            .look_up("hermes_cli._subprocess_compat:bounded_probe_run")
            .await?;
        let wmic_path = call(world, "shutil:which", Args::new([text("wmic")])).await?;
        let mut result = Val::None;
        if !wmic_path.is_none() {
            result = world
                .call(
                    &bounded_probe_run,
                    "__call__",
                    Args::new([list(vec![
                        wmic_path.clone(),
                        text("process"),
                        text("get"),
                        text("ProcessId,CommandLine"),
                        text("/FORMAT:LIST"),
                    ])])
                    .with("timeout", Val::Int(10))
                    .with("errors", text("ignore")),
                )
                .await?;
        }
        if result.is_none()
            || (!equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
            || !(world.is_true(&world.get(&result, "stdout").await?).await? || false)
        {
            let powershell = {
                let first_1 = call(world, "shutil:which", Args::new([text("powershell")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "shutil:which", Args::new([text("pwsh")])).await?
                }
            };
            if powershell.is_none() {
                return Ok(Val::None);
            }
            let ps_cmd = text(
                "Get-CimInstance Win32_Process | ForEach-Object {   'CommandLine=' + ($_.CommandLine -replace \"`r`n\",' ' -replace \"`n\",' ');   'ProcessId=' + $_.ProcessId;   '' }",
            );
            result = world
                .call(
                    &bounded_probe_run,
                    "__call__",
                    Args::new([list(vec![
                        powershell.clone(),
                        text("-NoProfile"),
                        text("-Command"),
                        ps_cmd.clone(),
                    ])])
                    .with("timeout", Val::Int(15))
                    .with("errors", text("ignore")),
                )
                .await?;
            if result.is_none() {
                return Ok(Val::None);
            }
        }
        Ok(
            if (!equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                || (world.get(&result, "stdout").await?.is_none())
            {
                Val::None
            } else {
                world.get(&result, "stdout").await?
            },
        )
    })
}

/// `hermes_cli.gateway:_filter_venv_launcher_stubs`
fn filter_venv_launcher_stubs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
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
                    return Ok(Flow::Return(pids.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let pid_set = call(world, "builtins:set", Args::new([pids.clone()])).await?;
        let drop = call(world, "builtins:set", Args::default()).await?;
        let mut ppid = Val::None;
        let mut each_3 = Each::of(world, &pids).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let pid = thing_4;
            let mut done_5 = block(async {
                ppid = world
                    .call(
                        &world
                            .call(&psutil, "Process", Args::new([pid.clone()]))
                            .await?,
                        "ppid",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.get(&psutil, "NoSuchProcess").await?,
                        world.get(&psutil, "AccessDenied").await?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !ppid.is_none() && (contains(world, &pid_set, &ppid).await?) {
                world.call(&drop, "add", Args::new([ppid.clone()])).await?;
            }
        }
        Ok(list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &pids).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let p = thing_9;
                if !(!contains(world, &drop, &p).await?) {
                    continue;
                }
                all_7.push(p.clone());
            }
            all_7
        }))
    })
}

/// `hermes_cli.gateway:find_gateway_pids`
fn find_gateway_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_pids = locals.take("exclude_pids");
        let all_profiles = locals.take("all_profiles");
        let exclude = call(
            world,
            "builtins:set",
            Args::new([{
                let first_1 = exclude_pids.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "builtins:set", Args::default()).await?
                }
            }]),
        )
        .await?;
        let pids = list(vec![]);
        if !world.is_true(&all_profiles).await? {
            let mut done_2 = block(async {
                call(
                    world,
                    "hermes_cli.gateway:_append_unique_pid",
                    Args::new([
                        pids.clone(),
                        call(
                            world,
                            "hermes_cli.gateway:_owned_gateway_pid",
                            Args::default(),
                        )
                        .await?,
                        exclude.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut pid = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.gateway:_get_service_pids",
                Args::default().with("all_profiles", all_profiles.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            pid = thing_5;
            call(
                world,
                "hermes_cli.gateway:_append_unique_pid",
                Args::new([pids.clone(), pid.clone(), exclude.clone()]),
            )
            .await?;
        }
        let mut include_restart_managers = Val::None;
        let mut done_6 = block(async {
            include_restart_managers = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway:supports_systemd_services",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?),
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    include_restart_managers = Val::Bool(false);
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
        let mut each_8 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.gateway:_scan_gateway_pids",
                Args::new([exclude.clone()])
                    .with("all_profiles", all_profiles.clone())
                    .with("include_restart_managers", include_restart_managers.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            pid = thing_9;
            call(
                world,
                "hermes_cli.gateway:_append_unique_pid",
                Args::new([pids.clone(), pid.clone(), exclude.clone()]),
            )
            .await?;
        }
        Ok(pids.clone())
    })
}

/// `hermes_cli.gateway:find_profile_gateway_processes`
fn find_profile_gateway_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_pids = locals.take("exclude_pids");
        let strict = locals.take("strict");
        let exclude = call(
            world,
            "builtins:set",
            Args::new([{
                let first_1 = exclude_pids.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "builtins:set", Args::default()).await?
                }
            }]),
        )
        .await?;
        let processes = list(vec![]);
        let mut get_running_pid = Val::None;
        let mut get_running_pid_identity_strict = Val::None;
        let mut list_profiles = Val::None;
        let mut done_2 = block(async {
            get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            get_running_pid_identity_strict = world
                .look_up("gateway.status:get_running_pid_identity_strict")
                .await?;
            list_profiles = world.look_up("hermes_cli.profiles:list_profiles").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    if world.is_true(&strict).await? {
                        return Err(error_3.clone());
                    }
                    return Ok(Flow::Return(processes.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut profiles = Val::None;
        let mut done_4 = block(async {
            profiles = world
                .call(&list_profiles, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    if world.is_true(&strict).await? {
                        return Err(error_5.clone());
                    }
                    return Ok(Flow::Return(processes.clone()));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut identity = Val::None;
        let mut pid = Val::None;
        let mut create_time = Val::None;
        let mut exc = Val::None;
        let mut each_6 = Each::of(world, &profiles).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let profile = thing_7;
            let mut done_8 = block(async {
                if world.is_true(&strict).await? {
                    identity = world
                        .call(
                            &get_running_pid_identity_strict,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Div,
                                &world.get(&profile, "path").await?,
                                &text("gateway.pid"),
                            )
                            .await?]),
                        )
                        .await?;
                    pid = if world.is_true(&identity).await? {
                        item(world, &identity, &Val::Int(0)).await?
                    } else {
                        Val::None
                    };
                    create_time = if world.is_true(&identity).await? {
                        item(world, &identity, &Val::Int(1)).await?
                    } else {
                        Val::Float(0.0)
                    };
                } else {
                    pid = world
                        .call(
                            &get_running_pid,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Div,
                                &world.get(&profile, "path").await?,
                                &text("gateway.pid"),
                            )
                            .await?])
                            .with("cleanup_stale", Val::Bool(false)),
                        )
                        .await?;
                    create_time = Val::Float(0.0);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        if world.is_true(&strict).await? {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "builtins:RuntimeError",
                                    Args::new([{
                                        let mut shown_10 = String::new();
                                        shown_10
                                            .push_str("Could not inspect gateway PID for profile ");
                                        shown_10 += &shown(
                                            world,
                                            &world.get(&profile, "name").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_10)
                                    }]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        }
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
            if pid.is_none()
                || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || (contains(world, &exclude, &pid).await?)
                || (contains(world, &seen, &pid).await?)
            {
                continue;
            }
            world.call(&seen, "add", Args::new([pid.clone()])).await?;
            world
                .call(
                    &processes,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:ProfileGatewayProcess",
                        Args::default()
                            .with("profile", world.get(&profile, "name").await?)
                            .with("path", world.get(&profile, "path").await?)
                            .with("pid", pid.clone())
                            .with("create_time", create_time.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(processes.clone())
    })
}

/// `hermes_cli.gateway:_scm_service_field`
fn scm_service_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        let field = locals.take("field");
        let getter = call(
            world,
            "builtins:getattr",
            Args::new([service.clone(), field.clone(), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_true(&call(world, "builtins:callable", Args::new([getter.clone()])).await?)
                .await?
            {
                world.call(&getter, "__call__", Args::default()).await?
            } else {
                world
                    .call(
                        &world.call(&service, "as_dict", Args::default()).await?,
                        "get",
                        Args::new([field.clone()]),
                    )
                    .await?
            },
        )
    })
}

/// `hermes_cli.gateway:find_windows_gateway_services`
fn find_windows_gateway_services(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut psutil_module = locals.take("psutil_module");
        let mut profile_processes = locals.take("profile_processes");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(list(vec![]));
        }
        let mut service_names_by_pid = Val::None;
        let mut indeterminate_services_by_pid = Val::None;
        let mut service_name = Val::None;
        let mut service_status = Val::None;
        let mut service_pid = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            if psutil_module.is_none() {
                psutil_module = world.look_up("psutil").await?;
            }
            if profile_processes.is_none() {
                profile_processes = call(
                    world,
                    "hermes_cli.gateway:find_profile_gateway_processes",
                    Args::default().with("strict", Val::Bool(true)),
                )
                .await?;
            }
            let hermes_owns_windows_service = world
                .look_up("hermes_cli.gateway_windows:hermes_owns_windows_service")
                .await?;
            let hermes_service_roots = world
                .look_up("hermes_cli.gateway_windows:hermes_service_roots")
                .await?;
            let hermes_roots = world
                .call(&hermes_service_roots, "__call__", Args::default())
                .await?;
            service_names_by_pid = NewDict::default().done();
            indeterminate_services_by_pid = NewDict::default().done();
            let mut owned = Val::None;
            let mut service_binpath = Val::None;
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&psutil_module, "win_service_iter", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let service = thing_3;
                let mut done_4 = block(async {
                    service_name = call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = call(
                                world,
                                "hermes_cli.gateway:_scm_service_field",
                                Args::new([service.clone(), text("name")]),
                            )
                            .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
                    if !world.is_true(&service_name).await? {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([text("SCM service has an empty name")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    owned = world
                        .call(
                            &hermes_owns_windows_service,
                            "__call__",
                            Args::new([service_name.clone(), text(""), hermes_roots.clone()]),
                        )
                        .await?;
                    if !world.is_true(&owned).await? {
                        let mut done_6 = block(async {
                            service_binpath = call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_7 = call(
                                        world,
                                        "hermes_cli.gateway:_scm_service_field",
                                        Args::new([service.clone(), text("binpath")]),
                                    )
                                    .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_8) = &done_6 {
                            let error_8 = error_8.clone();
                            if takes(
                                world,
                                &error_8,
                                &Val::tuple([
                                    world.get(&psutil_module, "AccessDenied").await?,
                                    world.name("builtins:OSError")?,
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
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        owned = world
                            .call(
                                &hermes_owns_windows_service,
                                "__call__",
                                Args::new([
                                    service_name.clone(),
                                    service_binpath.clone(),
                                    hermes_roots.clone(),
                                ]),
                            )
                            .await?;
                    }
                    if !world.is_true(&owned).await? {
                        return Ok(Flow::Continue);
                    }
                    service_status = call(
                        world,
                        "hermes_cli.gateway:_scm_service_field",
                        Args::new([service.clone(), text("status")]),
                    )
                    .await?;
                    service_pid = call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_9 = call(
                                world,
                                "hermes_cli.gateway:_scm_service_field",
                                Args::new([service.clone(), text("pid")]),
                            )
                            .await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_10) = &done_4 {
                    let error_10 = error_10.clone();
                    if takes(world, &error_10, &world.name("builtins:FileNotFoundError")?).await? {
                        done_4 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    } else if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                        exc = Val::from(error_10.clone());
                        done_4 = block(async {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "builtins:RuntimeError",
                                    Args::new([text("SCM service inspection failed")]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if equal(world, &service_status, &text("stopped")).await? {
                    continue;
                }
                if !equal(world, &service_status, &text("running")).await? {
                    if ordered(world, &service_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?
                    {
                        world
                            .call(
                                &world
                                    .call(
                                        &indeterminate_services_by_pid,
                                        "setdefault",
                                        Args::new([service_pid.clone(), list(vec![])]),
                                    )
                                    .await?,
                                "append",
                                Args::new([Val::tuple([
                                    service_name.clone(),
                                    service_status.clone(),
                                ])]),
                            )
                            .await?;
                    }
                    continue;
                }
                if ordered(world, &service_pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_11 = String::new();
                                shown_11.push_str("Running SCM service ");
                                shown_11 += &shown(world, &service_name, ' ', "").await?;
                                shown_11.push_str(" has no valid process ID");
                                Val::from(shown_11)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &world
                            .call(
                                &service_names_by_pid,
                                "setdefault",
                                Args::new([
                                    service_pid.clone(),
                                    call(world, "builtins:set", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        "add",
                        Args::new([service_name.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_12.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([text("SCM service enumeration failed")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let found = NewDict::default().done();
        let mut gateway_process = Val::None;
        let mut gateway_create_time = Val::None;
        let mut ancestor_pids = Val::None;
        let mut pid = Val::None;
        let mut indeterminate_services = Val::None;
        let mut shared_service_pids = Val::None;
        let mut service_process = Val::None;
        let mut service_create_time = Val::None;
        let mut descendant_processes = Val::None;
        let mut descendants = Val::None;
        let mut descendant_identities = Val::None;
        let mut each_13 = Each::of(world, &profile_processes).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let profile_process = thing_14;
            let mut done_15 = block(async {
                gateway_process = world
                    .call(
                        &psutil_module,
                        "Process",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([world.get(&profile_process, "pid").await?]),
                        )
                        .await?]),
                    )
                    .await?;
                gateway_create_time = call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(&gateway_process, "create_time", Args::default())
                        .await?]),
                )
                .await?;
                if (ordered(
                    world,
                    &world.get(&profile_process, "create_time").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?)
                    || (ordered(
                        world,
                        &call(
                            world,
                            "builtins:abs",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &gateway_create_time,
                                &world.get(&profile_process, "create_time").await?,
                            )
                            .await?]),
                        )
                        .await?,
                        &Val::Float(0.001),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([text(
                                "Gateway process identity changed during SCM discovery",
                            )]),
                        )
                        .await?,
                    )
                    .await);
                }
                ancestor_pids = list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(
                        world,
                        &world
                            .call(&gateway_process, "parents", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let parent = thing_18;
                        all_16.push(
                            call(
                                world,
                                "builtins:int",
                                Args::new([world.get(&parent, "pid").await?]),
                            )
                            .await?,
                        );
                    }
                    all_16
                });
                let mut each_19 = Each::of(world, &ancestor_pids).await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    pid = thing_20;
                    indeterminate_services = world
                        .call(
                            &indeterminate_services_by_pid,
                            "get",
                            Args::new([pid.clone(), list(vec![])]),
                        )
                        .await?;
                    if world.is_true(&indeterminate_services).await? {
                        let [part_21, part_22] = unpack(
                            world,
                            &item(world, &indeterminate_services, &Val::Int(0)).await?,
                        )
                        .await?;
                        service_name = part_21;
                        service_status = part_22;
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([{
                                    let mut shown_23 = String::new();
                                    shown_23.push_str("SCM service ");
                                    shown_23 += &shown(world, &service_name, ' ', "").await?;
                                    shown_23.push_str(" has indeterminate status: ");
                                    shown_23 += &shown(world, &service_status, ' ', "").await?;
                                    Val::from(shown_23)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                }
                shared_service_pids = list({
                    let mut all_24 = Vec::new();
                    let mut each_25 = Each::of(world, &ancestor_pids).await?;
                    while let Some(thing_26) = each_25.next(world).await? {
                        let pid_2 = thing_26;
                        if !(ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .call(
                                        &service_names_by_pid,
                                        "get",
                                        Args::new([
                                            pid_2.clone(),
                                            call(world, "builtins:set", Args::default()).await?,
                                        ]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_24.push(pid_2.clone());
                    }
                    all_24
                });
                if world.is_true(&shared_service_pids).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([op(
                                world,
                                Op::Add,
                                &text(
                                    "Gateway ownership is ambiguous under shared SCM host PID(s): ",
                                ),
                                &world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([list({
                                            let mut all_27 = Vec::new();
                                            let mut each_28 =
                                                Each::of(world, &shared_service_pids).await?;
                                            while let Some(thing_29) = each_28.next(world).await? {
                                                let pid_2 = thing_29;
                                                all_27.push(
                                                    call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([pid_2.clone()]),
                                                    )
                                                    .await?,
                                                );
                                            }
                                            all_27
                                        })]),
                                    )
                                    .await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await);
                }
                service_pid = {
                    let mut found_30 = None;
                    let mut each_32 = Each::of(world, &ancestor_pids).await?;
                    'search_31: while let Some(thing_33) = each_32.next(world).await? {
                        let pid_2 = thing_33;
                        if !(equal(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .call(
                                        &service_names_by_pid,
                                        "get",
                                        Args::new([
                                            pid_2.clone(),
                                            call(world, "builtins:set", Args::default()).await?,
                                        ]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?)
                        {
                            continue;
                        }
                        found_30 = Some(pid_2.clone());
                        break 'search_31;
                    }
                    match found_30 {
                        Some(found_30) => found_30,
                        None => Val::None,
                    }
                };
                if service_pid.is_none() {
                    return Ok(Flow::Continue);
                }
                service_name = call(
                    world,
                    "builtins:next",
                    Args::new([call(
                        world,
                        "builtins:iter",
                        Args::new([item(world, &service_names_by_pid, &service_pid).await?]),
                    )
                    .await?]),
                )
                .await?;
                service_process = world
                    .call(&psutil_module, "Process", Args::new([service_pid.clone()]))
                    .await?;
                service_create_time = call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(&service_process, "create_time", Args::default())
                        .await?]),
                )
                .await?;
                descendant_processes = world
                    .call(
                        &service_process,
                        "children",
                        Args::default().with("recursive", Val::Bool(true)),
                    )
                    .await?;
                descendants = call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_34 = Vec::new();
                        let mut each_35 = Each::of(world, &descendant_processes).await?;
                        while let Some(thing_36) = each_35.next(world).await? {
                            let child = thing_36;
                            all_34.push(
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([world.get(&child, "pid").await?]),
                                )
                                .await?,
                            );
                        }
                        all_34
                    })]),
                )
                .await?;
                if !contains(
                    world,
                    &descendants,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([world.get(&profile_process, "pid").await?]),
                    )
                    .await?,
                )
                .await?
                {
                    return Ok(Flow::Continue);
                }
                descendant_identities = call(
                    world,
                    "builtins:tuple",
                    Args::new([call(
                        world,
                        "builtins:sorted",
                        Args::new([list({
                            let mut all_37 = Vec::new();
                            let mut each_38 = Each::of(world, &descendant_processes).await?;
                            while let Some(thing_39) = each_38.next(world).await? {
                                let child = thing_39;
                                all_37.push(Val::tuple([
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([world.get(&child, "pid").await?]),
                                    )
                                    .await?,
                                    call(
                                        world,
                                        "builtins:float",
                                        Args::new([world
                                            .call(&child, "create_time", Args::default())
                                            .await?]),
                                    )
                                    .await?,
                                ]));
                            }
                            all_37
                        })]),
                    )
                    .await?]),
                )
                .await?;
                put_item(
                    world,
                    &found,
                    &service_name,
                    call(
                        world,
                        "hermes_cli.gateway:WindowsGatewayService",
                        Args::default()
                            .with("name", service_name.clone())
                            .with(
                                "profile",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&profile_process, "profile").await?]),
                                )
                                .await?,
                            )
                            .with("service_pid", service_pid.clone())
                            .with(
                                "gateway_pid",
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([world.get(&profile_process, "pid").await?]),
                                )
                                .await?,
                            )
                            .with("descendant_pids", descendants.clone())
                            .with("descendant_identities", descendant_identities.clone())
                            .with("service_create_time", service_create_time.clone())
                            .with("gateway_create_time", gateway_create_time.clone()),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_40) = &done_15 {
                let error_40 = error_40.clone();
                if takes(world, &error_40, &world.name("builtins:RuntimeError")?).await? {
                    done_15 = block(async {
                        return Err(error_40.clone());
                    })
                    .await;
                } else if takes(world, &error_40, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_40.clone());
                    done_15 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([{
                                    let mut shown_41 = String::new();
                                    shown_41.push_str(
                                        "Could not determine SCM ownership for gateway profile ",
                                    );
                                    shown_41 += &shown(
                                        world,
                                        &world.get(&profile_process, "profile").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_41)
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
            match done_15? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(list({
            let mut all_42 = Vec::new();
            let mut each_43 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([found.clone()])).await?,
            )
            .await?;
            while let Some(thing_44) = each_43.next(world).await? {
                let name = thing_44;
                all_42.push(item(world, &found, &name).await?);
            }
            all_42
        }))
    })
}

/// `hermes_cli.gateway:_gateway_run_args_for_profile`
fn gateway_run_args_for_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let idle_exit = locals.take("idle_exit");
        let sessions_only = locals.take("sessions_only");
        let listen = locals.take("listen");
        let runtime_command = world
            .look_up("hermes_cli._launchers:runtime_command")
            .await?;
        let on_demand_run_flags = world
            .look_up("hermes_cli.gateway_runtime_start:on_demand_run_flags")
            .await?;
        let selector = if !equal(world, &profile, &text("default")).await? {
            list(vec![text("--profile"), profile.clone()])
        } else {
            list(vec![])
        };
        let extra = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(&if world.is_true(&idle_exit).await? {
                        world
                            .call(
                                &on_demand_run_flags,
                                "__call__",
                                Args::new([sessions_only.clone()]),
                            )
                            .await?
                    } else {
                        Val::tuple([])
                    })
                    .await?,
            );
            all_1.extend(
                world
                    .items(&if world.is_true(&listen).await? {
                        Val::tuple([text("--listen"), listen.clone()])
                    } else {
                        Val::tuple([])
                    })
                    .await?,
            );
            all_1
        });
        world
            .call(
                &runtime_command,
                "__call__",
                Args::new([
                    world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?,
                    list({
                        let mut all_2 = Vec::new();
                        all_2.extend(world.items(&selector).await?);
                        all_2.push(text("gateway"));
                        all_2.push(text("run"));
                        all_2.push(text("--replace"));
                        all_2.extend(world.items(&extra).await?);
                        all_2
                    }),
                ]),
            )
            .await
    })
}

/// `hermes_cli.gateway:_extract_listen_arg`
fn extract_listen_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                Val::None,
                call(world, "builtins:iter", Args::new([argv.clone()])).await?,
            ]),
        )
        .await?;
        let mut raw = part_1;
        let it = part_2;
        let mut each_3 = Each::of(world, &it).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let token = thing_4;
            if equal(world, &token, &text("--")).await? {
                break;
            }
            raw = if equal(world, &token, &text("--listen")).await? {
                call(world, "builtins:next", Args::new([it.clone(), Val::None])).await?
            } else {
                if world
                    .is_true(
                        &world
                            .call(&token, "startswith", Args::new([text("--listen=")]))
                            .await?,
                    )
                    .await?
                {
                    item(
                        world,
                        &token,
                        &slice(world, Val::Int(9), Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    raw.clone()
                }
            };
        }
        if !world.is_true(&raw).await? {
            return Ok(Val::None);
        }
        let listenaddresserror = world
            .look_up("gateway.webapp_listener:ListenAddressError")
            .await?;
        let parse_listen_address = world
            .look_up("gateway.webapp_listener:parse_listen_address")
            .await?;
        let mut done_5 = block(async {
            let [part_6, part_7] = unpack(
                world,
                &world
                    .call(&parse_listen_address, "__call__", Args::new([raw.clone()]))
                    .await?,
            )
            .await?;
            let host = part_6;
            let port = part_7;
            return Ok(Flow::Return(if contains(world, &host, &text(":")).await? {
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("[");
                    shown_8 += &shown(world, &host, ' ', "").await?;
                    shown_8.push_str("]:");
                    shown_8 += &shown(world, &port, ' ', "").await?;
                    Val::from(shown_8)
                }
            } else {
                {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(world, &host, ' ', "").await?;
                    shown_9.push_str(":");
                    shown_9 += &shown(world, &port, ' ', "").await?;
                    Val::from(shown_9)
                }
            }));
        })
        .await;
        if let Err(error_10) = &done_5 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &listenaddresserror).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_capture_gateway_argv`
fn capture_gateway_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if ordered(world, &pid, &Val::Int(1), std::cmp::Ordering::is_le).await? {
            return Ok(Val::None);
        }
        let mut argv = Val::None;
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            argv = call(
                world,
                "builtins:list",
                Args::new([{
                    let first_2 = world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "cmdline",
                            Args::default(),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        if !world.is_true(&argv).await? {
            return Ok(Val::None);
        }
        let mut done_4 = block(async {
            let looks_like_gateway_command_line = world
                .look_up("gateway.status:looks_like_gateway_command_line")
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &looks_like_gateway_command_line,
                            "__call__",
                            Args::new([world
                                .call(&text(" "), "join", Args::new([argv.clone()]))
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(argv.clone())
    })
}

/// `hermes_cli.gateway:_prepare_profile_gateway_update_restart`
fn prepare_profile_gateway_update_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let pid = locals.take("pid");
        let argv = call(
            world,
            "hermes_cli.gateway:_capture_gateway_argv",
            Args::new([pid.clone()]),
        )
        .await?;
        if world.is_true(&argv).await?
            && (contains(world, &argv, &text("--external-supervisor")).await?)
        {
            return Ok(text("external-supervisor"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:launch_detached_profile_gateway_restart",
                    Args::new([profile.clone(), pid.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("detached"));
        }
        if world.is_true(&argv).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:launch_detached_gateway_restart_by_cmdline",
                        Args::new([
                            pid.clone(),
                            call(world, "builtins:list", Args::new([argv.clone()])).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("detached-cmdline"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:launch_detached_gateway_restart_by_cmdline`
fn launch_detached_gateway_restart_by_cmdline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_pid = locals.take("old_pid");
        let run_argv = locals.take("run_argv");
        let home = locals.take("home");
        let host = locals.take("host");
        Ok({
            let first_2 =
                Val::Bool(ordered(world, &old_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
            if world.is_true(&first_2).await? {
                {
                    let first_1 =
                        call(world, "builtins:bool", Args::new([run_argv.clone()])).await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.gateway:_spawn_gateway_restart_watcher",
                            Args::new([
                                old_pid.clone(),
                                call(world, "builtins:list", Args::new([run_argv.clone()])).await?,
                            ])
                            .with("host", host.clone())
                            .with("home", home.clone()),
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

/// `hermes_cli.gateway:launch_detached_profile_gateway_restart`
fn launch_detached_profile_gateway_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let old_pid = locals.take("old_pid");
        let argv = if ordered(world, &old_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            {
                let first_1 = call(
                    world,
                    "hermes_cli.gateway:_capture_gateway_argv",
                    Args::new([old_pid.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([])
                }
            }
        } else {
            Val::tuple([])
        };
        Ok({
            let first_2 =
                Val::Bool(ordered(world, &old_pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "hermes_cli.gateway:_spawn_gateway_restart_watcher",
                    Args::new([
                        old_pid.clone(),
                        call(
                            world,
                            "hermes_cli.gateway:_gateway_run_args_for_profile",
                            Args::new([profile.clone()])
                                .with(
                                    "idle_exit",
                                    Val::Bool(contains(world, &argv, &text("--idle-exit")).await?),
                                )
                                .with(
                                    "sessions_only",
                                    Val::Bool(
                                        contains(world, &argv, &text("--sessions-only")).await?,
                                    ),
                                )
                                .with(
                                    "listen",
                                    call(
                                        world,
                                        "hermes_cli.gateway:_extract_listen_arg",
                                        Args::new([argv.clone()]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    ])
                    .with(
                        "host",
                        Val::Bool(equal(world, &profile, &text("default")).await?),
                    ),
                )
                .await?
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.gateway:_spawn_gateway_restart_watcher`
fn spawn_gateway_restart_watcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_pid = locals.take("old_pid");
        let mut run_argv = locals.take("run_argv");
        let mut host = locals.take("host");
        let home = locals.take("home");
        if (ordered(world, &old_pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || !world.is_true(&run_argv).await?
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:settle_host_respawn",
                Args::new([run_argv.clone(), host.clone()])
                    .with("pid", old_pid.clone())
                    .with("home", home.clone()),
            )
            .await?,
        )
        .await?;
        run_argv = part_1;
        host = part_2;
        let windows_detach_flags_without_breakaway = world
            .look_up("hermes_cli._subprocess_compat:windows_detach_flags_without_breakaway")
            .await?;
        let windows_detach_popen_kwargs = world
            .look_up("hermes_cli._subprocess_compat:windows_detach_popen_kwargs")
            .await?;
        let mut respawn_cwd = text("");
        let mut respawn_env_overlay = NewDict::default().done();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_3 = block(async {
                let windowless_gateway_restart_spec = world
                    .look_up("hermes_cli.gateway_windows:windowless_gateway_restart_spec")
                    .await?;
                let [part_4, part_5, part_6] = unpack(
                    world,
                    &world
                        .call(
                            &windowless_gateway_restart_spec,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:list",
                                Args::new([run_argv.clone()]),
                            )
                            .await?])
                            .with("home", home.clone()),
                        )
                        .await?,
                )
                .await?;
                run_argv = part_4;
                respawn_cwd = part_5;
                respawn_env_overlay = part_6;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        respawn_cwd = text("");
                        respawn_env_overlay = NewDict::default().done();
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
        }
        let watcher = call(
            world,
            "hermes_cli.gateway:watcher_source",
            Args::new([old_pid.clone()])
                .with("respawn_cwd", respawn_cwd.clone())
                .with("respawn_env_overlay", respawn_env_overlay.clone())
                .with(
                    "timeout_s",
                    world
                        .look_up("hermes_cli.gateway:GATEWAY_RESTART_WATCHER_TIMEOUT_S")
                        .await?,
                )
                .with(
                    "project_root",
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
                    )
                    .await?,
                ),
        )
        .await?;
        let watcher_argv = list({
            let mut all_8 = Vec::new();
            all_8.push(world.look_up("sys:executable").await?);
            all_8.push(text("-c"));
            all_8.push(watcher.clone());
            all_8.push(call(world, "builtins:str", Args::new([old_pid.clone()])).await?);
            all_8.extend(world.items(&run_argv).await?);
            all_8
        });
        let devnull = {
            let new_9 = NewDict::default();
            new_9.put(text("stdout"), world.look_up("subprocess:DEVNULL").await?);
            new_9.put(text("stderr"), world.look_up("subprocess:DEVNULL").await?);
            new_9.done()
        };
        let popen_env = {
            let new_10 = NewDict::default();
            new_10.put(
                text("env"),
                call(
                    world,
                    "hermes_cli.gateway:restart_watcher_env",
                    Args::new([run_argv.clone()])
                        .with("host", host.clone())
                        .with("home", home.clone()),
                )
                .await?,
            );
            new_10.done()
        };
        let mut done_11 = block(async {
            call(
                world,
                "subprocess:Popen",
                Args::new([watcher_argv.clone()])
                    .all_named(&devnull, world)
                    .await?
                    .all_named(&popen_env, world)
                    .await?
                    .all_named(
                        &world
                            .call(&windows_detach_popen_kwargs, "__call__", Args::default())
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                done_11 = block(async {
                    let fallback_kwargs =
                        if equal(world, &world.look_up("sys:platform").await?, &text("win32"))
                            .await?
                        {
                            {
                                let new_13 = NewDict::default();
                                new_13.put(
                                    text("creationflags"),
                                    world
                                        .call(
                                            &windows_detach_flags_without_breakaway,
                                            "__call__",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                                new_13.done()
                            }
                        } else {
                            {
                                let new_14 = NewDict::default();
                                new_14.put(text("start_new_session"), Val::Bool(true));
                                new_14.done()
                            }
                        };
                    let mut done_15 = block(async {
                        call(
                            world,
                            "subprocess:Popen",
                            Args::new([watcher_argv.clone()])
                                .all_named(&devnull, world)
                                .await?
                                .all_named(&popen_env, world)
                                .await?
                                .all_named(&fallback_kwargs, world)
                                .await?,
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_16) = &done_15 {
                        let error_16 = error_16.clone();
                        if takes(world, &error_16, &world.name("builtins:OSError")?).await? {
                            done_15 = block(async {
                                return Ok(Flow::Return(Val::Bool(false)));
                            })
                            .await;
                        }
                    }
                    match done_15? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_systemd_unit_is_active`
fn systemd_unit_is_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway:get_systemd_unit_path",
                            Args::default().with("system", system.clone()),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![
                    text("is-active"),
                    call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                ])])
                .with("system", system.clone())
                .with("timeout", Val::Int(10))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?,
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
                    world.name("builtins:RuntimeError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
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
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world.get(&result, "stdout").await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &text("active"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_probe_systemd_service_running`
fn probe_systemd_service_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let selected_system = call(
            world,
            "hermes_cli.gateway:_select_systemd_scope",
            Args::new([system.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            selected_system.clone(),
            call(
                world,
                "hermes_cli.gateway:_systemd_unit_is_active",
                Args::new([selected_system.clone()]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.gateway:_parse_kv_pairs`
fn parse_kv_pairs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &items).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let item_ = thing_6;
                            if !(contains(world, &item_, &text("=")).await?) {
                                continue;
                            }
                            all_4.push(
                                world
                                    .call(&item_, "split", Args::new([text("="), Val::Int(1)]))
                                    .await?,
                            );
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_3).await?;
                let k = part_7;
                let v = part_8;
                new_1.put(k.clone(), world.call(&v, "strip", Args::default()).await?);
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.gateway:_systemctl_show`
fn systemctl_show(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let properties = locals.take("properties");
        let system = locals.take("system");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![
                    text("show"),
                    call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                    text("--no-pager"),
                    text("--property"),
                    world
                        .call(&text(","), "join", Args::new([properties.clone()]))
                        .await?,
                ])])
                .with(
                    "system",
                    call(
                        world,
                        "hermes_cli.gateway:_select_systemd_scope",
                        Args::new([system.clone()]),
                    )
                    .await?,
                )
                .with("timeout", Val::Int(10))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?,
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
                    world.name("builtins:RuntimeError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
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
        Ok(
            if equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.gateway:_parse_kv_pairs",
                    Args::new([world
                        .call(
                            &world.get(&result, "stdout").await?,
                            "splitlines",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.gateway:_unit_environment_value`
fn unit_environment_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let name = locals.take("name");
        let mut text_ = Val::None;
        let mut done_1 = block(async {
            text_ = world
                .call(
                    &unit_path,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
                )
                .await?;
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
        let mut each_3 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let mut body = world.call(&line, "strip", Args::default()).await?;
            if !(world
                .is_true(
                    &world
                        .call(&body, "startswith", Args::new([text("Environment=")]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            body = world
                .call(
                    &item(
                        world,
                        &body,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([text("Environment=")])).await?,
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
            if world
                .is_true(
                    &world
                        .call(&body, "startswith", Args::new([text("\"")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(&body, "endswith", Args::new([text("\"")]))
                            .await?,
                    )
                    .await?
            {
                body = world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &item(
                                            world,
                                            &body,
                                            &slice(world, Val::Int(1), Val::Int(-1), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        "replace",
                                        Args::new([text("\\\""), text("\"")]),
                                    )
                                    .await?,
                                "replace",
                                Args::new([text("\\\\"), text("\\")]),
                            )
                            .await?,
                        "replace",
                        Args::new([text("%%"), text("%")]),
                    )
                    .await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &body,
                            "startswith",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6 += &shown(world, &name, ' ', "").await?;
                                shown_6.push_str("=");
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok({
                    let first_5 = world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&body, "split", Args::new([text("="), Val::Int(1)]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::None
                    }
                });
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_hermes_home_pinned_by_unit`
fn hermes_home_pinned_by_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        call(
            world,
            "hermes_cli.gateway:_unit_environment_value",
            Args::new([unit_path.clone(), text("HERMES_HOME")]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_hermes_home_from_systemd_unit_file`
fn hermes_home_from_systemd_unit_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        call(
            world,
            "hermes_cli.gateway:_hermes_home_pinned_by_unit",
            Args::new([call(
                world,
                "hermes_cli.gateway:get_systemd_unit_path",
                Args::default().with("system", system.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_sync_hermes_home_from_systemd_unit`
fn sync_hermes_home_from_systemd_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if !world.is_true(&system).await? {
            return Ok(Val::None);
        }
        let mut unit_home = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "hermes_cli.gateway:_hermes_home_from_systemd_unit_file",
                        Args::default().with("system", Val::Bool(true)),
                    )
                    .await?;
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
        if !world.is_true(&unit_home).await? {
            let env_line = world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway:_systemctl_show",
                        Args::new([Val::tuple([text("Environment")])])
                            .with("system", Val::Bool(true)),
                    )
                    .await?,
                    "get",
                    Args::new([text("Environment"), text("")]),
                )
                .await?;
            unit_home = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:_parse_kv_pairs",
                                Args::new([world
                                    .call(&env_line, "split", Args::default())
                                    .await?]),
                            )
                            .await?,
                            "get",
                            Args::new([text("HERMES_HOME"), text("")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        if world.is_true(&unit_home).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_owner")
                        .await?,
                    "note_adopted_system_home",
                    Args::new([unit_home.clone()]),
                )
                .await?;
            let new_2 = unit_home.clone();
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("HERMES_HOME"),
                new_2,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_read_systemd_unit_properties`
fn read_systemd_unit_properties(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let properties = locals.take("properties");
        call(
            world,
            "hermes_cli.gateway:_systemctl_show",
            Args::new([properties.clone()]).with("system", system.clone()),
        )
        .await
    })
}

/// `hermes_cli.gateway:_positive_pid`
fn positive_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_2 = value.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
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
        Ok(
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                pid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway:_systemd_main_pid_from_props`
fn systemd_main_pid_from_props(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let props = locals.take("props");
        call(
            world,
            "hermes_cli.gateway:_positive_pid",
            Args::new([{
                let first_1 = world
                    .call(&props, "get", Args::new([text("MainPID"), text("0")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("0")
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_runtime_state_pid`
fn runtime_state_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway:_positive_pid",
                Args::new([world
                    .call(
                        &{
                            let first_2 = state.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("pid"), Val::Int(0)]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `hermes_cli.gateway:_systemd_main_pid`
fn systemd_main_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        call(
            world,
            "hermes_cli.gateway:_systemd_main_pid_from_props",
            Args::new([call(
                world,
                "hermes_cli.gateway:_read_systemd_unit_properties",
                Args::default().with("system", system.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_read_gateway_runtime_status`
fn read_gateway_runtime_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut state = Val::None;
        let mut done_1 = block(async {
            let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            state = world
                .call(&read_runtime_status, "__call__", Args::default())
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
        Ok(
            if world
                .is_instance(&state, &world.name("builtins:dict")?)
                .await?
            {
                state.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway:_systemd_cli_bits`
fn systemd_cli_bits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        Ok(if world.is_true(&system).await? {
            Val::tuple([text("sudo "), text(" --system"), text("")])
        } else {
            Val::tuple([text(""), text(""), text("--user ")])
        })
    })
}

/// `hermes_cli.gateway:_wait_for_systemd_service_restart`
fn wait_for_systemd_service_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let previous_pid = locals.take("previous_pid");
        let mut timeout = locals.take("timeout");
        let replacement_observed = locals.take("replacement_observed");
        let svc = call(
            world,
            "hermes_cli.gateway:get_service_name",
            Args::default(),
        )
        .await?;
        let scope_label = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway:_service_scope_label",
                    Args::new([system.clone()]),
                )
                .await?,
                "capitalize",
                Args::default(),
            )
            .await?;
        if timeout.is_none() {
            timeout = call(
                world,
                "hermes_cli.gateway:_systemd_restart_wait_timeout",
                Args::default().with("system", system.clone()),
            )
            .await?;
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let mut printed_runtime_wait = Val::Bool(false);
        let mut new_pid = Val::None;
        let mut gateway_state = Val::None;
        let mut reason = Val::None;
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let props = call(
                world,
                "hermes_cli.gateway:_read_systemd_unit_properties",
                Args::default().with("system", system.clone()),
            )
            .await?;
            let active_state = world
                .call(&props, "get", Args::new([text("ActiveState"), text("")]))
                .await?;
            let sub_state = world
                .call(&props, "get", Args::new([text("SubState"), text("")]))
                .await?;
            let mut done_1 = block(async {
                new_pid = world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_writes")
                            .await?,
                        "running_gateway_pid",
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
                        new_pid = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            new_pid = {
                let first_3 = new_pid.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_main_pid_from_props",
                        Args::new([props.clone()]),
                    )
                    .await?
                }
            };
            let mut runtime_state = call(
                world,
                "hermes_cli.gateway:_read_gateway_runtime_status",
                Args::default(),
            )
            .await?;
            let runtime_pid = call(
                world,
                "hermes_cli.gateway:_runtime_state_pid",
                Args::new([runtime_state.clone()]),
            )
            .await?;
            if !previous_pid.is_none()
                && !replacement_observed.is_none()
                && !world.is_true(&replacement_observed).await?
                && {
                    let mut found_4 = false;
                    let mut each_6 = Each::of(
                        world,
                        &Val::tuple([
                            {
                                let first_8 = new_pid.clone();
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    Val::Int(0)
                                }
                            },
                            runtime_pid.clone(),
                        ]),
                    )
                    .await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let p = thing_7;
                        if ((ordered(world, &p, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                            && (!equal(world, &p, &previous_pid).await?))
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                }
            {
                world
                    .call(
                        &replacement_observed,
                        "append",
                        Args::new([Val::Bool(true)]),
                    )
                    .await?;
            }
            if (equal(world, &active_state, &text("active")).await?)
                && world.is_true(&new_pid).await?
                && (previous_pid.is_none() || (!equal(world, &new_pid, &previous_pid).await?))
            {
                if !equal(world, &runtime_pid, &new_pid).await? {
                    runtime_state = call(
                        world,
                        "hermes_cli.gateway:_read_gateway_runtime_status",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&runtime_state).await?
                        && (!equal(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway:_runtime_state_pid",
                                Args::new([runtime_state.clone()]),
                            )
                            .await?,
                            &new_pid,
                        )
                        .await?)
                    {
                        runtime_state = Val::None;
                    }
                }
                gateway_state = world
                    .call(
                        &{
                            let first_9 = runtime_state.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("gateway_state")]),
                    )
                    .await?;
                if contains(
                    world,
                    &Val::tuple([text("running"), text("degraded")]),
                    &gateway_state,
                )
                .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("✓ ");
                            shown_10 += &shown(world, &scope_label, ' ', "").await?;
                            shown_10.push_str(" service restarted (PID ");
                            shown_10 += &shown(world, &new_pid, ' ', "").await?;
                            shown_10.push_str(")");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
                    if equal(world, &gateway_state, &text("degraded")).await? {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_11 = String::new();
                                shown_11.push_str("⚠ ");
                                shown_11 += &shown(world, &scope_label, ' ', "").await?;
                                shown_11
                                    .push_str(" gateway is DEGRADED — see `hermes gateway status`");
                                Val::from(shown_11)
                            }]),
                        )
                        .await?;
                    }
                    return Ok(Val::Bool(true));
                }
                if equal(world, &gateway_state, &text("startup_failed")).await? {
                    reason = {
                        let first_12 = world
                            .call(
                                &{
                                    let first_13 = runtime_state.clone();
                                    if world.is_true(&first_13).await? {
                                        first_13
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("exit_reason")]),
                            )
                            .await?;
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            text("startup failed")
                        }
                    };
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_14 = String::new();
                            shown_14.push_str("⚠ ");
                            shown_14 += &shown(world, &scope_label, ' ', "").await?;
                            shown_14.push_str(" service process restarted (PID ");
                            shown_14 += &shown(world, &new_pid, ' ', "").await?;
                            shown_14.push_str("), but gateway startup failed: ");
                            shown_14 += &shown(world, &reason, ' ', "").await?;
                            Val::from(shown_14)
                        }]),
                    )
                    .await?;
                    return Ok(Val::Bool(false));
                }
                if !world.is_true(&printed_runtime_wait).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_15 = String::new();
                            shown_15.push_str("⏳ ");
                            shown_15 += &shown(world, &scope_label, ' ', "").await?;
                            shown_15.push_str(" service process started (PID ");
                            shown_15 += &shown(world, &new_pid, ' ', "").await?;
                            shown_15.push_str("); waiting for gateway runtime...");
                            Val::from(shown_15)
                        }]),
                    )
                    .await?;
                    printed_runtime_wait = Val::Bool(true);
                }
            }
            if (equal(world, &active_state, &text("activating")).await?)
                && (equal(world, &sub_state, &text("auto-restart")).await?)
            {
                call(world, "time:sleep", Args::new([Val::Int(1)])).await?;
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_systemd_unit_is_start_limited",
                        Args::new([props.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.gateway:_print_systemd_start_limit_wait",
                    Args::default().with("system", system.clone()),
                )
                .await?;
                return Ok(Val::Bool(false));
            }
            call(world, "time:sleep", Args::new([Val::Int(2)])).await?;
        }
        let [part_16, part_17, part_18] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_16;
        let _unused = part_17;
        let user_flag = part_18;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_19 = String::new();
                shown_19.push_str("⚠ ");
                shown_19 += &shown(world, &scope_label, ' ', "").await?;
                shown_19.push_str(" service did not become active within ");
                shown_19 += &shown(
                    world,
                    &call(world, "builtins:int", Args::new([timeout.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_19.push_str("s.\n  Check status: ");
                shown_19 += &shown(world, &sudo, ' ', "").await?;
                shown_19.push_str("hermes gateway status\n  Check logs:   journalctl ");
                shown_19 += &shown(world, &user_flag, ' ', "").await?;
                shown_19.push_str("-u ");
                shown_19 += &shown(world, &svc, ' ', "").await?;
                shown_19.push_str(" -l --since '2 min ago'");
                Val::from(shown_19)
            }]),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway:_systemd_restart_wait_timeout`
fn systemd_restart_wait_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let parse_systemd_duration_to_us = world
            .look_up("gateway.shutdown_forensics:parse_systemd_duration_to_us")
            .await?;
        let props = call(
            world,
            "hermes_cli.gateway:_read_systemd_unit_properties",
            Args::default().with("system", system.clone()).with(
                "properties",
                Val::tuple([text("RestartUSec"), text("TimeoutStartUSec")]),
            ),
        )
        .await?;
        let mut supervisor_budget = Val::Float(0.0);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("RestartUSec"), text("TimeoutStartUSec")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let raw = world
                .call(&props, "get", Args::new([name.clone(), text("")]))
                .await?;
            let duration_us = if world
                .is_true(&world.call(&raw, "isdigit", Args::default()).await?)
                .await?
            {
                call(world, "builtins:int", Args::new([raw.clone()])).await?
            } else {
                world
                    .call(
                        &parse_systemd_duration_to_us,
                        "__call__",
                        Args::new([raw.clone()]),
                    )
                    .await?
            };
            if !duration_us.is_none() {
                supervisor_budget = change(
                    world,
                    Op::Add,
                    &supervisor_budget,
                    &op(world, Op::Div, &duration_us, &Val::Int(1_000_000)).await?,
                )
                .await?;
            }
        }
        op(world, Op::Add, &Val::Float(60.0), &supervisor_budget).await
    })
}

/// `hermes_cli.gateway:_systemd_unit_is_start_limited`
fn systemd_unit_is_start_limited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let props = locals.take("props");
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world
                                .call(&props, "get", Args::new([text("Result"), text("")]))
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    world
                        .call(
                            &world
                                .call(&props, "get", Args::new([text("SubState"), text("")]))
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                ]),
                &text("start-limit-hit"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_systemd_error_indicates_start_limit`
fn systemd_error_indicates_start_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let parts = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("stderr"), text("stdout"), text("output")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attr = thing_2;
            let value = call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), attr.clone(), Val::None]),
            )
            .await?;
            if world.is_true(&value).await? {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([
                            if world
                                .is_instance(&value, &world.name("builtins:bytes")?)
                                .await?
                            {
                                world
                                    .call(
                                        &value,
                                        "decode",
                                        Args::default().with("errors", text("replace")),
                                    )
                                    .await?
                            } else {
                                call(world, "builtins:str", Args::new([value.clone()])).await?
                            },
                        ]),
                    )
                    .await?;
            }
        }
        let text_ = world
            .call(
                &world
                    .call(&text("\n"), "join", Args::new([parts.clone()]))
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            (contains(world, &text_, &text("start-limit-hit")).await?)
                || (contains(world, &text_, &text("start request repeated too quickly")).await?)
                || (contains(world, &text_, &text("start-limit")).await?),
        ))
    })
}

/// `hermes_cli.gateway:_systemd_service_is_start_limited`
fn systemd_service_is_start_limited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        call(
            world,
            "hermes_cli.gateway:_systemd_unit_is_start_limited",
            Args::new([call(
                world,
                "hermes_cli.gateway:_read_systemd_unit_properties",
                Args::default().with("system", system.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_print_systemd_start_limit_wait`
fn print_systemd_start_limit_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let svc = call(
            world,
            "hermes_cli.gateway:get_service_name",
            Args::default(),
        )
        .await?;
        let scope_label = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway:_service_scope_label",
                    Args::new([system.clone()]),
                )
                .await?,
                "capitalize",
                Args::default(),
            )
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_1;
        let scope_flag = part_2;
        let user_flag = part_3;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("⏳ ");
                shown_4 += &shown(world, &scope_label, ' ', "").await?;
                shown_4.push_str(" service is temporarily rate-limited by systemd.");
                Val::from(shown_4)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  systemd is refusing another immediate start after repeated exits.",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("  Wait for the start-limit window to expire, then run: ");
                shown_5 += &shown(world, &sudo, ' ', "").await?;
                shown_5.push_str("hermes gateway restart");
                shown_5 += &shown(world, &scope_flag, ' ', "").await?;
                Val::from(shown_5)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  Or clear the failed state manually: systemctl ");
                shown_6 += &shown(world, &user_flag, ' ', "").await?;
                shown_6.push_str("reset-failed ");
                shown_6 += &shown(world, &svc, ' ', "").await?;
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("  Check logs: journalctl ");
                shown_7 += &shown(world, &user_flag, ' ', "").await?;
                shown_7.push_str("-u ");
                shown_7 += &shown(world, &svc, ' ', "").await?;
                shown_7.push_str(" -l --since '5 min ago'");
                Val::from(shown_7)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_recover_pending_systemd_restart`
fn recover_pending_systemd_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let previous_pid = locals.take("previous_pid");
        let props = call(
            world,
            "hermes_cli.gateway:_read_systemd_unit_properties",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if !world.is_true(&props).await? {
            return Ok(Val::Bool(false));
        }
        let mut read_runtime_status = Val::None;
        let mut done_1 = block(async {
            read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if !(world
            .is_true(
                &world
                    .call(
                        &{
                            let first_3 = world
                                .call(&read_runtime_status, "__call__", Args::default())
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("restart_requested")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let active_state = world
            .call(&props, "get", Args::new([text("ActiveState"), text("")]))
            .await?;
        if (equal(world, &active_state, &text("activating")).await?)
            && (equal(
                world,
                &world
                    .call(&props, "get", Args::new([text("SubState"), text("")]))
                    .await?,
                &text("auto-restart"),
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "⏳ Service restart already pending — waiting for systemd relaunch...",
                )]),
            )
            .await?;
            return call(
                world,
                "hermes_cli.gateway:_wait_for_systemd_service_restart",
                Args::default()
                    .with("system", system.clone())
                    .with("previous_pid", previous_pid.clone()),
            )
            .await;
        }
        if (equal(world, &active_state, &text("failed")).await?)
            && ((equal(
                world,
                &world
                    .call(&props, "get", Args::new([text("ExecMainStatus"), text("")]))
                    .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .look_up("hermes_cli.gateway:GATEWAY_SERVICE_RESTART_EXIT_CODE")
                        .await?]),
                )
                .await?,
            )
            .await?)
                || (equal(
                    world,
                    &world
                        .call(&props, "get", Args::new([text("Result"), text("")]))
                        .await?,
                    &text("exit-code"),
                )
                .await?))
        {
            let svc = call(
                world,
                "hermes_cli.gateway:get_service_name",
                Args::default(),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("↻ Clearing failed state for pending ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_service_scope_label",
                            Args::new([system.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" service restart...");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("reset-failed"), svc.clone()])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(false))
                    .with("timeout", Val::Int(30)),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("start"), svc.clone()])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(false))
                    .with("timeout", Val::Int(90)),
            )
            .await?;
            return call(
                world,
                "hermes_cli.gateway:_wait_for_systemd_service_restart",
                Args::default()
                    .with("system", system.clone())
                    .with("previous_pid", previous_pid.clone()),
            )
            .await;
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway:_parse_launchd_pid_from_list_output`
fn parse_launchd_pid_from_list_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output = locals.take("output");
        let mut each_1 = Each::of(
            world,
            &world.call(&output, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let stripped = world.call(&line, "strip", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(
                            &stripped,
                            "startswith",
                            Args::new([Val::tuple([text("\"PID\""), text("PID")])]),
                        )
                        .await?,
                )
                .await?
                && (contains(world, &stripped, &text("=")).await?)
            {
                return call(
                    world,
                    "hermes_cli.gateway:_positive_pid",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &item(
                                                world,
                                                &world
                                                    .call(
                                                        &stripped,
                                                        "split",
                                                        Args::new([text("="), Val::Int(1)]),
                                                    )
                                                    .await?,
                                                &Val::Int(1),
                                            )
                                            .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "rstrip",
                                    Args::new([text(";")]),
                                )
                                .await?,
                            "strip",
                            Args::new([text("\"")]),
                        )
                        .await?]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_parse_launchd_pid_from_print_output`
fn parse_launchd_pid_from_print_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output = locals.take("output");
        let mut each_1 = Each::of(
            world,
            &world.call(&output, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let stripped = world.call(&line, "strip", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&stripped, "startswith", Args::new([text("pid = ")]))
                        .await?,
                )
                .await?
            {
                return call(
                    world,
                    "hermes_cli.gateway:_positive_pid",
                    Args::new([world
                        .call(
                            &item(
                                world,
                                &stripped,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([text("pid = ")]))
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
                        .await?]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_launchd_print_service_pid`
fn launchd_print_service_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let domain = locals.take("domain");
        let label = locals.take("label");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![text("launchctl"), text("print"), {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &domain, ' ', "").await?;
                    shown_2.push_str("/");
                    shown_2 += &shown(world, &label, ' ', "").await?;
                    Val::from(shown_2)
                }])])
                .with("timeout", Val::Int(5))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?
                .with("check", Val::Bool(false)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        Ok(Val::tuple([
            Val::Bool(true),
            call(
                world,
                "hermes_cli.gateway:_parse_launchd_pid_from_print_output",
                Args::new([world.get(&result, "stdout").await?]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.gateway:_launchd_service_registered`
fn launchd_service_registered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let timeout = locals.take("timeout");
        let result = call(
            world,
            "subprocess:run",
            Args::new([list(vec![text("launchctl"), text("list"), label.clone()])])
                .with("timeout", timeout.clone())
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?
                .with("check", Val::Bool(false)),
        )
        .await?;
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_locate_launchd_gateway_service`
fn locate_launchd_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let uid = call(world, "os:getuid", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("gui/");
                    shown_3 += &shown(world, &uid, ' ', "").await?;
                    Val::from(shown_3)
                },
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("user/");
                    shown_4 += &shown(world, &uid, ' ', "").await?;
                    Val::from(shown_4)
                },
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let domain = thing_2;
            let [part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_launchd_print_service_pid",
                    Args::new([domain.clone(), label.clone()]),
                )
                .await?,
            )
            .await?;
            let loaded = part_5;
            let pid = part_6;
            if world.is_true(&loaded).await? {
                return Ok(Val::tuple([domain.clone(), pid.clone()]));
            }
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `hermes_cli.gateway:_probe_launchd_service_running`
fn probe_launchd_service_running(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway:get_launchd_plist_path",
                        Args::default(),
                    )
                    .await?,
                    "exists",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.gateway:_launchctl_label_supervising_process",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:get_launchd_label",
                        Args::default(),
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

/// `hermes_cli.gateway:_s6_gateway_snapshot`
fn s6_gateway_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gateway_pids = locals.take("gateway_pids");
        let detect_service_manager = world
            .look_up("hermes_cli.service_manager:detect_service_manager")
            .await?;
        let get_service_manager = world
            .look_up("hermes_cli.service_manager:get_service_manager")
            .await?;
        if !equal(
            world,
            &world
                .call(&detect_service_manager, "__call__", Args::default())
                .await?,
            &text("s6"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let service_name = {
            let mut shown_1 = String::new();
            shown_1.push_str("gateway-");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_current_profile_name",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let mgr = world
            .call(&get_service_manager, "__call__", Args::default())
            .await?;
        let value_2 = Val::Bool(false);
        let mut service_installed = value_2.clone();
        let mut service_running = value_2.clone();
        let mut done_3 = block(async {
            let service_dir = call(
                world,
                "builtins:getattr",
                Args::new([mgr.clone(), text("scandir"), Val::None]),
            )
            .await?;
            if !service_dir.is_none() {
                service_installed = world
                    .call(
                        &op(world, Op::Div, &service_dir, &service_name).await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    service_installed = Val::Bool(false);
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
        if world.is_true(&service_installed).await? {
            let mut done_5 = block(async {
                service_running = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&mgr, "is_running", Args::new([service_name.clone()]))
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        service_running = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        call(
            world,
            "hermes_cli.gateway:GatewayRuntimeSnapshot",
            Args::default()
                .with("manager", text("s6 (container supervisor)"))
                .with("service_installed", service_installed.clone())
                .with("service_running", service_running.clone())
                .with("gateway_pids", gateway_pids.clone())
                .with("service_scope", text("s6")),
        )
        .await
    })
}

/// `hermes_cli.gateway:get_gateway_runtime_snapshot`
fn get_gateway_runtime_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let gateway_pids = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "hermes_cli.gateway:find_gateway_pids",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_termux", Args::default()).await?)
            .await?
        {
            return call(
                world,
                "hermes_cli.gateway:GatewayRuntimeSnapshot",
                Args::default()
                    .with("manager", text("Termux / manual process"))
                    .with("gateway_pids", gateway_pids.clone()),
            )
            .await;
        }
        let is_container = world.look_up("hermes_constants:is_container").await?;
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&is_container, "__call__", Args::default())
                        .await?,
                )
                .await?
        {
            let mut done_1 = block(async {
                let snapshot = call(
                    world,
                    "hermes_cli.gateway:_s6_gateway_snapshot",
                    Args::new([gateway_pids.clone()]),
                )
                .await?;
                if !snapshot.is_none() {
                    return Ok(Flow::Return(snapshot.clone()));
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
            return call(
                world,
                "hermes_cli.gateway:GatewayRuntimeSnapshot",
                Args::default()
                    .with("manager", text("docker (foreground)"))
                    .with("gateway_pids", gateway_pids.clone()),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_probe_systemd_service_running",
                    Args::default().with("system", system.clone()),
                )
                .await?,
            )
            .await?;
            let selected_system = part_3;
            let service_running = part_4;
            let scope_label = call(
                world,
                "hermes_cli.gateway:_service_scope_label",
                Args::new([selected_system.clone()]),
            )
            .await?;
            return call(
                world,
                "hermes_cli.gateway:GatewayRuntimeSnapshot",
                Args::default()
                    .with("manager", {
                        let mut shown_5 = String::new();
                        shown_5.push_str("systemd (");
                        shown_5 += &shown(world, &scope_label, ' ', "").await?;
                        shown_5.push_str(")");
                        Val::from(shown_5)
                    })
                    .with(
                        "service_installed",
                        world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:get_systemd_unit_path",
                                    Args::default().with("system", selected_system.clone()),
                                )
                                .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with("service_running", service_running.clone())
                    .with("gateway_pids", gateway_pids.clone())
                    .with("service_scope", scope_label.clone()),
            )
            .await;
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
            .await?
        {
            return call(
                world,
                "hermes_cli.gateway:GatewayRuntimeSnapshot",
                Args::default()
                    .with("manager", text("launchd"))
                    .with(
                        "service_installed",
                        world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:get_launchd_plist_path",
                                    Args::default(),
                                )
                                .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "service_running",
                        call(
                            world,
                            "hermes_cli.gateway:_probe_launchd_service_running",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("gateway_pids", gateway_pids.clone())
                    .with("service_scope", text("launchd")),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.gateway:GatewayRuntimeSnapshot",
            Args::default()
                .with("manager", text("manual process"))
                .with("gateway_pids", gateway_pids.clone()),
        )
        .await
    })
}

/// `hermes_cli.gateway:_format_gateway_pids`
fn format_gateway_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let limit = locals.take("limit");
        let rendered = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &if limit.is_none() {
                    pids.clone()
                } else {
                    item(
                        world,
                        &pids,
                        &slice(world, Val::None, limit.clone(), Val::None).await?,
                    )
                    .await?
                },
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pid = thing_3;
                if !(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?) {
                    continue;
                }
                all_1.push(call(world, "builtins:str", Args::new([pid.clone()])).await?);
            }
            all_1
        });
        if !limit.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([pids.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world
                .call(&rendered, "append", Args::new([text("...")]))
                .await?;
        }
        world
            .call(&text(", "), "join", Args::new([rendered.clone()]))
            .await
    })
}

/// `hermes_cli.gateway:_print_gateway_process_mismatch`
fn print_gateway_process_mismatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        if !(world
            .is_true(&world.get(&snapshot, "has_process_service_mismatch").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::default()).await?;
        let pids_line = {
            let mut shown_1 = String::new();
            shown_1.push_str("  PID(s): ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_format_gateway_pids",
                    Args::new([world.get(&snapshot, "gateway_pids").await?])
                        .with("limit", Val::None),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_launchd_unsupported_marker_exists",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(world, "builtins:print", Args::new([text("⚠ Gateway is running as a detached fallback process — launchd cannot supervise it")])).await?;
            call(world, "builtins:print", Args::new([pids_line.clone()])).await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Auto-start at login and auto-restart on crash are NOT available.",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("  Stop it with: hermes gateway stop")]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "⚠ Gateway process is running for this profile, but the service is not active",
                )]),
            )
            .await?;
            call(world, "builtins:print", Args::new([pids_line.clone()])).await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  This is usually a manual foreground/tmux/nohup run, so `hermes gateway`",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  can refuse to start another copy until this process stops.",
                )]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_multiplex_standalone_reason`
fn print_multiplex_standalone_reason(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded_standalone_warning_lines = world
            .look_up("hermes_cli.gateway_multiplex_mode:recorded_standalone_warning_lines")
            .await?;
        let mut each_1 = Each::of(
            world,
            &if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway:gateway_service_owner")
                                .await?,
                            "adopted_foreign_service_account",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                Val::tuple([])
            } else {
                world
                    .call(
                        &recorded_standalone_warning_lines,
                        "__call__",
                        Args::default(),
                    )
                    .await?
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_served_ingress_urls`
fn print_served_ingress_urls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut format_ingress_url_lines = Val::None;
        let mut urls = Val::None;
        let mut done_1 = block(async {
            format_ingress_url_lines = world
                .look_up("hermes_cli.gateway_multiplex_served:format_ingress_url_lines")
                .await?;
            let served_profile_ingress_urls = world
                .look_up("hermes_cli.gateway_multiplex_served:served_profile_ingress_urls")
                .await?;
            urls = world
                .call(
                    &served_profile_ingress_urls,
                    "__call__",
                    Args::new([profile.clone()]),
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
        if !world.is_true(&urls).await? {
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([text("Inbound callback URLs on the shared listener:")]),
        )
        .await?;
        let mut line = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&urls, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let name = part_5;
            let per_platform = part_6;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &format_ingress_url_lines,
                        "__call__",
                        Args::new([per_platform.clone()]).with(
                            "indent",
                            if !world.is_true(&profile).await? {
                                {
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("  ");
                                    shown_9 += &shown(world, &name, ' ', "").await?;
                                    shown_9.push_str("/");
                                    Val::from(shown_9)
                                }
                            } else {
                                text("  ")
                            },
                        ),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                line = thing_8;
                call(world, "builtins:print", Args::new([line.clone()])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_unserved_shared_ingress`
fn print_unserved_shared_ingress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut unserved = Val::None;
        let mut done_1 = block(async {
            let served_profile_unserved_platforms = world
                .look_up("hermes_cli.gateway_multiplex_served:served_profile_unserved_platforms")
                .await?;
            unserved = world
                .call(
                    &served_profile_unserved_platforms,
                    "__call__",
                    Args::new([{
                        let first_2 = profile.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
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
        if !world.is_true(&unserved).await? {
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::default()).await?;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&unserved, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let platform = part_6;
            let reason = part_7;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("  ⚠ ");
                    shown_8 += &shown(world, &platform, ' ', "").await?;
                    shown_8.push_str(": ");
                    shown_8 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::new([text("  Enable it on the default profile (shared ingress serves every profile), or disable it here.")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_other_profiles_gateway_status`
fn print_other_profiles_gateway_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            let current = world
                .call(&get_active_profile_name, "__call__", Args::default())
                .await?;
            let other_processes = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:find_profile_gateway_processes",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !(!equal(world, &world.get(&p, "profile").await?, &current).await?) {
                        continue;
                    }
                    all_2.push(p.clone());
                }
                all_2
            });
            if !world.is_true(&other_processes).await? {
                return Ok(Flow::Return(Val::None));
            }
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([text("Other profiles:")]),
            )
            .await?;
            let mut each_5 = Each::of(world, &other_processes).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let proc = thing_6;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("  ✓ ");
                        shown_7 +=
                            &shown(world, &world.get(&proc, "profile").await?, ' ', "<16s").await?;
                        shown_7.push_str(" — PID ");
                        shown_7 += &shown(world, &world.get(&proc, "pid").await?, ' ', "").await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.gateway:_print_duplicate_credential_warnings`
fn print_duplicate_credential_warnings(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let duplicate_credential_findings = world
                .look_up("hermes_cli.gateway_migrate:duplicate_credential_findings")
                .await?;
            let lines = world
                .call(&duplicate_credential_findings, "__call__", Args::default())
                .await?;
            if world.is_true(&lines).await? {
                call(world, "builtins:print", Args::default()).await?;
                let mut each_3 = Each::of(world, &lines).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let line = thing_4;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("⚠ ");
                            shown_5 += &shown(world, &line, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_gateway_list`
fn gateway_list(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut list_profiles = Val::None;
        let mut get_active_profile_name = Val::None;
        let mut done_1 = block(async {
            list_profiles = world.look_up("hermes_cli.profiles:list_profiles").await?;
            get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("Unable to list profiles.")]),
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
        let profiles = world
            .call(&list_profiles, "__call__", Args::default())
            .await?;
        if !world.is_true(&profiles).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No profiles found.")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let current = world
            .call(&get_active_profile_name, "__call__", Args::default())
            .await?;
        call(world, "builtins:print", Args::new([text("Gateways:")])).await?;
        let mut pid = Val::None;
        let mut get_running_pid = Val::None;
        let mut each_3 = Each::of(world, &profiles).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let prof = thing_4;
            let marker = if world
                .is_true(&world.get(&prof, "gateway_running").await?)
                .await?
            {
                text("✓")
            } else {
                text("✗")
            };
            let label = op(
                world,
                Op::Add,
                &world.get(&prof, "name").await?,
                &if equal(world, &world.get(&prof, "name").await?, &current).await? {
                    text(" (current)")
                } else {
                    text("")
                },
            )
            .await?;
            let parts = list(vec![{
                let mut shown_5 = String::new();
                shown_5.push_str("  ");
                shown_5 += &shown(world, &marker, ' ', "").await?;
                shown_5.push_str(" ");
                shown_5 += &shown(world, &label, ' ', "<24s").await?;
                Val::from(shown_5)
            }]);
            if world
                .is_true(&world.get(&prof, "gateway_running").await?)
                .await?
            {
                pid = Val::None;
                let mut done_6 = block(async {
                    get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
                    pid = world
                        .call(
                            &get_running_pid,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Div,
                                &world.get(&prof, "path").await?,
                                &text("gateway.pid"),
                            )
                            .await?])
                            .with("cleanup_stale", Val::Bool(false)),
                        )
                        .await?;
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
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world.is_true(&pid).await? {
                    world
                        .call(
                            &parts,
                            "append",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("PID ");
                                shown_8 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                } else if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
                            Args::new([world.get(&prof, "name").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &parts,
                            "append",
                            Args::new([text("served by the default multiplexer")]),
                        )
                        .await?;
                }
            } else {
                world
                    .call(&parts, "append", Args::new([text("not running")]))
                    .await?;
            }
            call(
                world,
                "builtins:print",
                Args::new([world
                    .call(&text(" — "), "join", Args::new([parts.clone()]))
                    .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:kill_gateway_processes`
fn kill_gateway_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let exclude_pids = locals.take("exclude_pids");
        let all_profiles = locals.take("all_profiles");
        let mut killed = Val::Int(0);
        let mut pids = call(
            world,
            "hermes_cli.gateway:find_gateway_pids",
            Args::default()
                .with("exclude_pids", exclude_pids.clone())
                .with("all_profiles", all_profiles.clone()),
        )
        .await?;
        let mut pid = Val::None;
        if world.is_true(&all_profiles).await? {
            let partition_gateway_pids_by_scope = world
                .look_up("hermes_cli.update_fleet_scope:partition_gateway_pids_by_scope")
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &world
                    .call(
                        &partition_gateway_pids_by_scope,
                        "__call__",
                        Args::new([pids.clone()]),
                    )
                    .await?,
            )
            .await?;
            pids = part_1;
            let foreign = part_2;
            let mut each_3 = Each::of(world, &foreign).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                pid = part_5;
                let home = part_6;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("↷ PID ");
                        shown_7 += &shown(world, &pid, ' ', "").await?;
                        shown_7.push_str(": gateway of ");
                        shown_7 += &shown(
                            world,
                            &if world.is_true(&home).await? {
                                op(
                                    world,
                                    Op::Add,
                                    &op(world, Op::Add, &text("another Hermes home ("), &home)
                                        .await?,
                                    &text(")"),
                                )
                                .await?
                            } else {
                                text("an unreadable home")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_7.push_str(" — left alone");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            }
        }
        let mut expected_start_time = Val::None;
        let mut get_process_start_time = Val::None;
        let mut exc = Val::None;
        let mut each_8 = Each::of(world, &pids).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            pid = thing_9;
            let mut done_10 = block(async {
                expected_start_time = Val::None;
                if world.is_true(&force).await? {
                    if call(
                        world,
                        "hermes_cli.gateway:_capture_gateway_argv",
                        Args::new([pid.clone()]),
                    )
                    .await?
                    .is_none()
                    {
                        return Ok(Flow::Continue);
                    }
                    get_process_start_time = world
                        .look_up("gateway.status:get_process_start_time")
                        .await?;
                    expected_start_time = world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?;
                }
                call(
                    world,
                    "hermes_cli.gateway:terminate_pid",
                    Args::new([pid.clone()])
                        .with("force", force.clone())
                        .with("expected_start_time", expected_start_time.clone()),
                )
                .await?;
                killed = change(world, Op::Add, &killed, &Val::Int(1)).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &world.name("builtins:ProcessLookupError")?,
                )
                .await?
                {
                    done_10 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_11, &world.name("builtins:PermissionError")?).await? {
                    done_10 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_12 = String::new();
                                shown_12.push_str("⚠ Permission denied to kill PID ");
                                shown_12 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_12)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_13 = String::new();
                                shown_13.push_str("Failed to kill PID ");
                                shown_13 += &shown(world, &pid, ' ', "").await?;
                                shown_13.push_str(": ");
                                shown_13 += &shown(world, &exc, ' ', "").await?;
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
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(killed.clone())
    })
}

/// `hermes_cli.gateway:_reaper_candidate_is_supervisor_owned`
fn reaper_candidate_is_supervisor_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let mut parent = world
                .call(
                    &world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?,
                    "parent",
                    Args::default(),
                )
                .await?;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([world
                        .look_up("hermes_cli.gateway:_REAPER_SUPERVISOR_WALK_LIMIT")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let _unused = thing_3;
                if parent.is_none() {
                    break;
                }
                let scope_4 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    if equal(
                        world,
                        &world
                            .call(
                                &{
                                    let first_6 =
                                        world.call(&parent, "name", Args::default()).await?;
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
                        &text("services.exe"),
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                parent = world.call(&parent, "parent", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.gateway:_reap_unsupervised_gateway_orphans`
fn reap_unsupervised_gateway_orphans(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra_exclude = locals.take("extra_exclude");
        let min_age_s = locals.shared("min_age_s");
        let mut supervised_host = Val::None;
        let mut done_1 = block(async {
            supervised_host = call(
                world,
                "hermes_cli.gateway:supports_systemd_services",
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
                    supervised_host = Val::Bool(true);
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
        if world.is_true(&supervised_host).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?
        {
            let mut task_name = Val::None;
            let mut done_3 = block(async {
                let get_task_name = world
                    .look_up("hermes_cli.gateway_windows:get_task_name")
                    .await?;
                task_name = world
                    .call(&get_task_name, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        task_name = text("Hermes_Gateway");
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
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_windows_scheduled_task_supervises",
                        Args::new([task_name.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::Bool(false));
            }
        }
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let write_planned_stop_marker = world
            .look_up("gateway.status:write_planned_stop_marker")
            .await?;
        let own = call(
            world,
            "hermes_cli.gateway:_reaper_exclusion_pids",
            Args::new([extra_exclude.clone()]),
        )
        .await?;
        let mut orphans = Val::None;
        let mut done_5 = block(async {
            orphans = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:find_gateway_pids",
                        Args::default().with("exclude_pids", own.clone()),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let p = thing_8;
                    if !(world.is_true(&p).await?
                        && (ordered(world, &p, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                        && !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.gateway:_reaper_candidate_is_supervisor_owned",
                                    Args::new([p.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    all_6.push(p.clone());
                }
                all_6
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_5 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &min_age_s.get(),
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let process_age_seconds = Shared::of(
                world
                    .look_up("hermes_cli.dashboard_procs:_process_age_seconds")
                    .await?,
            );
            let old_enough = world.closure(
                "hermes_cli.gateway:_reap_unsupervised_gateway_orphans.<locals>._old_enough",
                &[],
                reap_unsupervised_gateway_orphans_old_enough,
                vec![Param {
                    name: "pid",
                    kind: "",
                    default: None,
                }],
                &[
                    ("_process_age_seconds", &process_age_seconds),
                    ("min_age_s", &min_age_s),
                ],
            );
            orphans = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &orphans).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let p = thing_12;
                    if !(world
                        .is_true(
                            &world
                                .call(&old_enough, "__call__", Args::new([p.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_10.push(p.clone());
                }
                all_10
            });
        }
        if !world.is_true(&orphans).await? {
            return Ok(Val::Bool(false));
        }
        let orphan_identity = NewDict::default().done();
        let mut pid = Val::None;
        let mut each_13 = Each::of(world, &orphans).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            pid = thing_14;
            let start = world
                .call(
                    &get_process_start_time,
                    "__call__",
                    Args::new([pid.clone()]),
                )
                .await?;
            if !start.is_none() {
                put_item(world, &orphan_identity, &pid, start.clone()).await?;
            }
        }
        let mut reaped = Val::Bool(false);
        let mut each_15 = Each::of(world, &orphans).await?;
        while let Some(thing_16) = each_15.next(world).await? {
            pid = thing_16;
            let scope_17 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_17).await?;
            let done_18 = block(async {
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
            match leave(world, &scope_17, done_18).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
                .await?
            {
                reaped = Val::Bool(true);
                continue;
            }
            let mut done_19 = block(async {
                call(
                    world,
                    "os:kill",
                    Args::new([pid.clone(), world.look_up("signal:SIGTERM").await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_20) = &done_19 {
                let error_20 = error_20.clone();
                if takes(
                    world,
                    &error_20,
                    &world.name("builtins:ProcessLookupError")?,
                )
                .await?
                {
                    done_19 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_20, &world.name("builtins:PermissionError")?).await? {
                    done_19 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_21 = String::new();
                                shown_21
                                    .push_str("⚠ Permission denied to kill orphaned gateway PID ");
                                shown_21 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_21)
                            }]),
                        )
                        .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_19? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            reaped = Val::Bool(true);
        }
        call(
            world,
            "hermes_cli.gateway:_force_kill_survivors",
            Args::new([list({
                let mut all_22 = Vec::new();
                let mut each_23 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:_await_gateway_exit",
                        Args::new([orphans.clone()]).with("pid_exists", pid_exists.clone()),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_24) = each_23.next(world).await? {
                    let pid_2 = thing_24;
                    if !((contains(world, &orphan_identity, &pid_2).await?)
                        && (equal(
                            world,
                            &world
                                .call(
                                    &get_process_start_time,
                                    "__call__",
                                    Args::new([pid_2.clone()]),
                                )
                                .await?,
                            &item(world, &orphan_identity, &pid_2).await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_22.push(pid_2.clone());
                }
                all_22
            })]),
        )
        .await?;
        Ok(reaped.clone())
    })
}

/// `hermes_cli.gateway:_reap_unsupervised_gateway_orphans.<locals>._old_enough`
fn reap_unsupervised_gateway_orphans_old_enough(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let process_age_seconds = locals.shared("_process_age_seconds");
        let min_age_s = locals.shared("min_age_s");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &process_age_seconds.get(),
                            "__call__",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    &min_age_s.get(),
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.gateway:_reaper_exclusion_pids`
fn reaper_exclusion_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra_exclude = locals.take("extra_exclude");
        let mut own = op(
            world,
            Op::Or,
            &set(
                world,
                vec![call(world, "os:getpid", Args::default()).await?],
            )
            .await?,
            &{
                let first_1 = extra_exclude.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "builtins:set", Args::default()).await?
                }
            },
        )
        .await?;
        let scope_2 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            own = change(
                world,
                Op::Or,
                &own,
                &call(
                    world,
                    "hermes_cli.gateway:_get_service_pids",
                    Args::default().with("all_profiles", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_4 = block(async {
            let pid_from_record = world.look_up("gateway.status:_pid_from_record").await?;
            let read_gateway_lock_record = world
                .look_up("gateway.status:_read_gateway_lock_record")
                .await?;
            let read_pid_record = world.look_up("gateway.status:_read_pid_record").await?;
            let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            let recorded_pids = set(world, {
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &Val::tuple([
                        world
                            .call(&read_pid_record, "__call__", Args::default())
                            .await?,
                        world
                            .call(&read_gateway_lock_record, "__call__", Args::default())
                            .await?,
                    ]),
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let rec = thing_7;
                    all_5.push(
                        world
                            .call(&pid_from_record, "__call__", Args::new([rec.clone()]))
                            .await?,
                    );
                }
                all_5
            })
            .await?;
            world
                .call(
                    &recorded_pids,
                    "add",
                    Args::new([world
                        .call(
                            &get_running_pid,
                            "__call__",
                            Args::default().with("cleanup_stale", Val::Bool(false)),
                        )
                        .await?]),
                )
                .await?;
            let mut psutil = Val::None;
            let mut parent = Val::None;
            let mut each_8 = Each::of(world, &recorded_pids).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let recorded = thing_9;
                if !world.is_true(&recorded).await?
                    || (ordered(world, &recorded, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                {
                    continue;
                }
                world
                    .call(&own, "add", Args::new([recorded.clone()]))
                    .await?;
                let mut done_10 = block(async {
                    psutil = world.look_up("psutil").await?;
                    parent = world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([recorded.clone()]))
                                .await?,
                            "parent",
                            Args::default(),
                        )
                        .await?;
                    while !parent.is_none() {
                        world
                            .call(&own, "add", Args::new([world.get(&parent, "pid").await?]))
                            .await?;
                        parent = world.call(&parent, "parent", Args::default()).await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_11) = &done_10 {
                    let error_11 = error_11.clone();
                    if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                        done_10 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_10? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_4 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(own.clone())
    })
}

/// `hermes_cli.gateway:_await_gateway_exit`
fn await_gateway_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let pid_exists = locals.take("pid_exists");
        let mut sleep = locals.take("sleep");
        let grace_s = locals.take("grace_s");
        let poll_s = locals.take("poll_s");
        if sleep.is_none() {
            sleep = world.look_up("time:sleep").await?;
        }
        let mut survivors = call(world, "builtins:list", Args::new([pids.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        call(
                            world,
                            "builtins:int",
                            Args::new([op(world, Op::Div, &grace_s, &poll_s).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        let is_ended_10 = 'whole_3: {
            while let Some(thing_2) = each_1.next(world).await? {
                let _unused = thing_2;
                survivors = list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &survivors).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let p = thing_6;
                        if !(world
                            .is_true(
                                &world
                                    .call(&pid_exists, "__call__", Args::new([p.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_4.push(p.clone());
                    }
                    all_4
                });
                if !world.is_true(&survivors).await? {
                    break 'whole_3 false;
                }
                world
                    .call(&sleep, "__call__", Args::new([poll_s.clone()]))
                    .await?;
            }
            true
        };
        if is_ended_10 {
            survivors = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &survivors).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let p = thing_9;
                    if !(world
                        .is_true(
                            &world
                                .call(&pid_exists, "__call__", Args::new([p.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_7.push(p.clone());
                }
                all_7
            });
        }
        Ok(survivors.clone())
    })
}

/// `hermes_cli.gateway:_force_kill_survivors`
fn force_kill_survivors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let survivors = locals.take("survivors");
        let mut kill = locals.take("kill");
        kill = {
            let first_1 = kill.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.look_up("os:kill").await?
            }
        };
        let mut each_2 = Each::of(world, &survivors).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let pid = thing_3;
            world.call(&world.look_up("hermes_cli.gateway:logger").await?, "warning", Args::new([text("Gateway PID %s did not exit within %.0fs of the stop request (SIGTERM, or the planned-stop marker on Windows) — sending SIGKILL. A kill during a WAL checkpoint can corrupt state.db; the next start will run an integrity check."), pid.clone(), world.look_up("hermes_cli.gateway:_ORPHAN_EXIT_GRACE_SECONDS").await?])).await?;
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([Val::tuple([
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ])]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                world
                    .call(
                        &kill,
                        "__call__",
                        Args::new([
                            pid.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    world.look_up("signal").await?,
                                    text("SIGKILL"),
                                    world.look_up("signal:SIGTERM").await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:stop_profile_gateway`
fn stop_profile_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expected_pid = locals.take("expected_pid");
        let mut get_running_pid = Val::None;
        let mut remove_pid_file = Val::None;
        let mut done_1 = block(async {
            get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            remove_pid_file = world.look_up("gateway.status:remove_pid_file").await?;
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
        let pid = call(
            world,
            "hermes_cli.gateway:_owned_gateway_pid",
            Args::default(),
        )
        .await?;
        if !expected_pid.is_none() && (!equal(world, &pid, &expected_pid).await?) {
            return Ok(Val::Bool(false));
        }
        if pid.is_none() {
            return Ok(
                if !world
                    .call(&get_running_pid, "__call__", Args::default())
                    .await?
                    .is_none()
                {
                    Val::Bool(false)
                } else {
                    call(
                        world,
                        "hermes_cli.gateway:_reap_unsupervised_gateway_orphans",
                        Args::default(),
                    )
                    .await?
                },
            );
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?
        {
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            let drain_gateway_pid = world
                .look_up("hermes_cli.gateway_windows:_drain_gateway_pid")
                .await?;
            let force_terminate_known_gateway_pids = world
                .look_up("hermes_cli.gateway_windows:_force_terminate_known_gateway_pids")
                .await?;
            let windows_stop_drain_timeout = world
                .look_up("hermes_cli.gateway_windows:_windows_stop_drain_timeout")
                .await?;
            let expected_start_time = world
                .call(
                    &get_process_start_time,
                    "__call__",
                    Args::new([pid.clone()]),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &drain_gateway_pid,
                            "__call__",
                            Args::new([
                                pid.clone(),
                                world
                                    .call(&windows_stop_drain_timeout, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &force_terminate_known_gateway_pids,
                        "__call__",
                        Args::new([{
                            let new_3 = NewDict::default();
                            new_3.put(pid.clone(), expected_start_time.clone());
                            new_3.done()
                        }]),
                    )
                    .await?;
            }
        } else {
            call(
                world,
                "hermes_cli.gateway:_mark_planned_stop",
                Args::new([pid.clone()]),
            )
            .await?;
            let mut done_4 = block(async {
                call(
                    world,
                    "os:kill",
                    Args::new([pid.clone(), world.look_up("signal:SIGTERM").await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ProcessLookupError")?).await? {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_5, &world.name("builtins:PermissionError")?).await? {
                    done_4 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("⚠ Permission denied to kill PID ");
                                shown_6 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(20)])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let _unused = thing_8;
            if !(world
                .is_true(
                    &world
                        .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                        .await?,
                )
                .await?)
            {
                break;
            }
            call(world, "time:sleep", Args::new([Val::Float(0.5)])).await?;
        }
        if world
            .call(&get_running_pid, "__call__", Args::default())
            .await?
            .is_none()
        {
            world
                .call(&remove_pid_file, "__call__", Args::default())
                .await?;
        }
        if !expected_pid.is_none() {
            return Ok(Val::Bool(true));
        }
        let mut done_9 = block(async {
            call(
                world,
                "hermes_cli.gateway:_reap_unsupervised_gateway_orphans",
                Args::default().with(
                    "extra_exclude",
                    if world.is_true(&pid).await? {
                        set(world, vec![pid.clone()]).await?
                    } else {
                        Val::None
                    },
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_10.clone());
                done_9 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([
                                text("orphan reap after stop_profile_gateway failed: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:is_linux`
fn is_linux(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "sys:platform.startswith", Args::new([text("linux")])).await
    })
}

/// `hermes_cli.gateway:_wsl_systemd_operational`
fn wsl_systemd_operational(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:_systemd_operational",
            Args::default().with("system", Val::Bool(true)),
        )
        .await
    })
}

/// `hermes_cli.gateway:_systemd_operational`
fn systemd_operational(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("is-system-running")])])
                    .with("system", system.clone())
                    .with("timeout", Val::Int(5))
                    .all_named(
                        &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                        world,
                    )
                    .await?,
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
                    world.name("builtins:RuntimeError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                    world.name("builtins:OSError")?,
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
        Ok(Val::Bool(
            contains(
                world,
                &set(
                    world,
                    vec![
                        text("running"),
                        text("degraded"),
                        text("starting"),
                        text("initializing"),
                    ],
                )
                .await?,
                &world
                    .call(
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:supports_systemd_services`
fn supports_systemd_services(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
            .await?)
            || world
                .is_true(&call(world, "hermes_cli.gateway:is_termux", Args::default()).await?)
                .await?
            || (call(world, "shutil:which", Args::new([text("systemctl")]))
                .await?
                .is_none())
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_wsl", Args::default()).await?)
            .await?
        {
            return call(
                world,
                "hermes_cli.gateway:_wsl_systemd_operational",
                Args::default(),
            )
            .await;
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_container", Args::default()).await?)
            .await?
        {
            return Ok({
                let first_1 = call(
                    world,
                    "hermes_cli.gateway:_systemd_operational",
                    Args::default().with("system", Val::Bool(false)),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_operational",
                        Args::default().with("system", Val::Bool(true)),
                    )
                    .await?
                }
            });
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:is_macos`
fn is_macos(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            equal(
                world,
                &world.look_up("sys:platform").await?,
                &text("darwin"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:is_windows`
fn is_windows(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?,
        ))
    })
}

/// `hermes_cli.gateway:_gw_windows`
fn gw_windows(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gateway_windows = world.look_up("hermes_cli.gateway_windows").await?;
        Ok(gateway_windows.clone())
    })
}

/// `hermes_cli.gateway:_windows_scheduled_task_state`
fn windows_scheduled_task_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let quoted_name = world
            .call(&task_name, "replace", Args::new([text("'"), text("''")]))
            .await?;
        let ps_cmd = {
            let mut shown_1 = String::new();
            shown_1.push_str("$ErrorActionPreference = 'Stop'; $s = [Activator]::CreateInstance([type]::GetTypeFromProgID('Schedule.Service')); $s.Connect(); try { $t = $s.GetFolder('\\').GetTask('");
            shown_1 += &shown(world, &quoted_name, ' ', "").await?;
            shown_1.push_str("'); @('Unknown', 'Disabled', 'Queued', 'Ready', 'Running')[[int]$t.State] } catch { $e = $_.Exception; while ($e.InnerException) { $e = $e.InnerException }; if ($e.HResult -in @(-2147024894, -2147024893)) { 'MISSING' } else { throw } }");
            Val::from(shown_1)
        };
        let mut done_2 = block(async {
            let powershell = {
                let first_3 = call(world, "shutil:which", Args::new([text("powershell")])).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(world, "shutil:which", Args::new([text("pwsh")])).await?
                }
            };
            if powershell.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let windows_hide_flags = world
                .look_up("hermes_cli._subprocess_compat:windows_hide_flags")
                .await?;
            let result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    powershell.clone(),
                    text("-NoProfile"),
                    text("-NonInteractive"),
                    text("-Command"),
                    ps_cmd.clone(),
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("ignore"))
                .with("timeout", Val::Int(10))
                .with(
                    "creationflags",
                    world
                        .call(&windows_hide_flags, "__call__", Args::default())
                        .await?,
                )
                .with("check", Val::Bool(false)),
            )
            .await?;
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return({
                let first_4 = world
                    .call(
                        &{
                            let first_5 = world.get(&result, "stdout").await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            }));
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                ]),
            )
            .await?
            {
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

/// `hermes_cli.gateway:_windows_scheduled_task_supervises`
fn windows_scheduled_task_supervises(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_name = locals.take("task_name");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("hermes_cli.gateway:_WINDOWS_TASK_SUPERVISOR_STATES")
                    .await?,
                &call(
                    world,
                    "hermes_cli.gateway:_windows_scheduled_task_state",
                    Args::new([task_name.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_gateway_detached_env`
fn gateway_detached_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:env_var_enabled",
            Args::new([text("HERMES_GATEWAY_DETACHED")]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_stdin_is_tty`
fn stdin_is_tty(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_2 = world.look_up("sys:stdin").await?;
                        if world.is_true(&first_2).await? {
                            call(world, "sys:stdin.isatty", Args::default()).await?
                        } else {
                            first_2
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_windows_gateway_should_absorb_console_controls`
fn windows_gateway_should_absorb_console_controls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_gateway_detached_env",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !(world
                .is_true(&call(world, "hermes_cli.gateway:_stdin_is_tty", Args::default()).await?)
                .await?),
        ))
    })
}

/// `hermes_cli.gateway:_windows_console_window_attached`
fn windows_console_window_attached(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let ctypes = world.look_up("ctypes").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world.get(&ctypes, "windll.kernel32").await?,
                            "GetConsoleWindow",
                            Args::default(),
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

/// `hermes_cli.gateway:_windows_gateway_breakaway_state`
fn windows_gateway_breakaway_state(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let windows_gateway_breakaway_env = world
            .look_up("hermes_cli._subprocess_compat:_WINDOWS_GATEWAY_BREAKAWAY_ENV")
            .await?;
        world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("1"), Val::Bool(true));
                    new_1.put(text("0"), Val::Bool(false));
                    new_1.done()
                },
                "get",
                Args::new([call(
                    world,
                    "os:environ.pop",
                    Args::new([windows_gateway_breakaway_env.clone(), Val::None]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.gateway:_profile_name_from_home`
fn profile_name_from_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let default = locals.take("default");
        let profile_id_re = world.look_up("hermes_constants:PROFILE_ID_RE").await?;
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .get(
                    &world
                        .call(
                            &home,
                            "relative_to",
                            Args::new([world
                                .call(
                                    &op(world, Op::Div, &default, &text("profiles")).await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    "parts",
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
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &profile_id_re,
                            "match",
                            Args::new([item(world, &parts, &Val::Int(0)).await?]),
                        )
                        .await?,
                )
                .await?
        {
            return item(world, &parts, &Val::Int(0)).await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_native_service_homes`
fn native_service_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account_default_hermes_home = world
            .look_up("hermes_constants:account_default_hermes_home")
            .await?;
        let sudo_invoker_default_home = world
            .look_up("hermes_constants:sudo_invoker_default_home")
            .await?;
        let homes = set(
            world,
            vec![
                world
                    .call(
                        &world
                            .call(&account_default_hermes_home, "__call__", Args::default())
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            ],
        )
        .await?;
        let sudo_home = world
            .call(&sudo_invoker_default_home, "__call__", Args::default())
            .await?;
        if !sudo_home.is_none() {
            world
                .call(
                    &homes,
                    "add",
                    Args::new([world.call(&sudo_home, "resolve", Args::default()).await?]),
                )
                .await?;
        }
        Ok(homes.clone())
    })
}

/// `hermes_cli.gateway:_bare_unit_pinned_home`
fn bare_unit_pinned_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let unit_dir = if equal(
            world,
            &call(world, "os:geteuid", Args::default()).await?,
            &Val::Int(0),
        )
        .await?
        {
            world.look_up("hermes_cli.gateway:_SYSTEM_UNIT_DIR").await?
        } else {
            call(
                world,
                "hermes_cli.gateway:user_systemd_unit_dir",
                Args::default(),
            )
            .await?
        };
        let pinned = call(
            world,
            "hermes_cli.gateway:_hermes_home_pinned_by_unit",
            Args::new([op(world, Op::Div, &unit_dir, &{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world.look_up("hermes_cli.gateway:_SERVICE_BASE").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".service");
                Val::from(shown_1)
            })
            .await?]),
        )
        .await?;
        if !world.is_true(&pinned).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:Path",
                                    Args::new([pinned.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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

/// `hermes_cli.gateway:_home_owns_bare_service_name`
fn home_owns_bare_service_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok(Val::Bool(
            (contains(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_native_service_homes",
                    Args::default(),
                )
                .await?,
                &home,
            )
            .await?)
                || (equal(
                    world,
                    &home,
                    &call(
                        world,
                        "hermes_cli.gateway:_bare_unit_pinned_home",
                        Args::default(),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.gateway:_profile_suffix`
fn profile_suffix(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hashlib = world.look_up("hashlib").await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let home = world
            .call(
                &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_home_owns_bare_service_name",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text(""));
        }
        let name = call(
            world,
            "hermes_cli.gateway:_profile_name_from_home",
            Args::new([
                home.clone(),
                world
                    .call(
                        &world
                            .call(&get_default_hermes_root, "__call__", Args::default())
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        Ok({
            let first_1 = name.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &hashlib,
                                    "sha256",
                                    Args::new([world
                                        .call(
                                            &call(world, "builtins:str", Args::new([home.clone()]))
                                                .await?,
                                            "encode",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(8), Val::None).await?,
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway:_current_profile_name`
fn current_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        Ok({
            let first_1 = world
                .call(
                    &profile_name_for_home,
                    "__call__",
                    Args::new([
                        call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                    ]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.gateway:_profile_suffix", Args::default()).await?
            }
        })
    })
}

/// `hermes_cli.gateway:_profile_arg`
fn profile_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let default_root = locals.take("default_root");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let home = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway:Path",
                    Args::new([{
                        let first_1 = hermes_home.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            call(
                                world,
                                "builtins:str",
                                Args::new([call(
                                    world,
                                    "hermes_cli.gateway:get_hermes_home",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?
                        }
                    }]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let default = if world.is_true(&default_root).await? {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway:Path",
                        Args::new([default_root.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        } else {
            world
                .call(
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        };
        if equal(world, &home, &default).await? {
            return Ok(text(""));
        }
        let name = call(
            world,
            "hermes_cli.gateway:_profile_name_from_home",
            Args::new([home.clone(), default.clone()]),
        )
        .await?;
        Ok(if world.is_true(&name).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("--profile ");
                shown_2 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_2)
            }
        } else {
            text("")
        })
    })
}

/// `hermes_cli.gateway:get_service_name`
fn get_service_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suffix = call(world, "hermes_cli.gateway:_profile_suffix", Args::default()).await?;
        Ok(if world.is_true(&suffix).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world.look_up("hermes_cli.gateway:_SERVICE_BASE").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("-");
                shown_1 += &shown(world, &suffix, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            world.look_up("hermes_cli.gateway:_SERVICE_BASE").await?
        })
    })
}

/// `hermes_cli.gateway:user_systemd_unit_dir`
fn user_systemd_unit_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_real_home = world.look_up("hermes_constants:get_real_home").await?;
        let config_home = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("XDG_CONFIG_HOME"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let base = if world.is_true(&config_home).await? {
            call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([config_home.clone()]),
            )
            .await?
        } else {
            op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.gateway:Path",
                    Args::new([world
                        .call(&get_real_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
                &text(".config"),
            )
            .await?
        };
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &base, &text("systemd")).await?,
            &text("user"),
        )
        .await
    })
}

/// `hermes_cli.gateway:get_systemd_unit_path`
fn get_systemd_unit_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let name = call(
            world,
            "hermes_cli.gateway:get_service_name",
            Args::default(),
        )
        .await?;
        if world.is_true(&system).await? {
            return op(
                world,
                Op::Div,
                &world.look_up("hermes_cli.gateway:_SYSTEM_UNIT_DIR").await?,
                &{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &name, ' ', "").await?;
                    shown_1.push_str(".service");
                    Val::from(shown_1)
                },
            )
            .await;
        }
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway:user_systemd_unit_dir",
                Args::default(),
            )
            .await?,
            &{
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &name, ' ', "").await?;
                shown_2.push_str(".service");
                Val::from(shown_2)
            },
        )
        .await
    })
}

/// `hermes_cli.gateway:SystemScopeRequiresRootError.__str__`
fn system_scope_requires_root_error_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.is_true(&world.get(&this, "args").await?).await? {
            item(world, &world.get(&this, "args").await?, &Val::Int(0)).await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.gateway:_user_runtime_dir`
fn user_runtime_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:Path",
            Args::new([{
                let first_2 = call(
                    world,
                    "os:environ.get",
                    Args::new([text("XDG_RUNTIME_DIR")]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("/run/user/");
                        shown_1 += &shown(
                            world,
                            &call(world, "os:getuid", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_user_dbus_socket_path`
fn user_dbus_socket_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway:_user_runtime_dir",
                Args::default(),
            )
            .await?,
            &text("bus"),
        )
        .await
    })
}

/// `hermes_cli.gateway:_user_systemd_private_socket_path`
fn user_systemd_private_socket_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.gateway:_user_runtime_dir",
                    Args::default(),
                )
                .await?,
                &text("systemd"),
            )
            .await?,
            &text("private"),
        )
        .await
    })
}

/// `hermes_cli.gateway:_path_exists_safe`
fn path_exists_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&path, "exists", Args::default()).await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_runtime_dir_is_ours`
fn runtime_dir_is_ours(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime_dir = locals.take("runtime_dir");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .get(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway:Path",
                                        Args::new([runtime_dir.clone()]),
                                    )
                                    .await?,
                                    "stat",
                                    Args::default(),
                                )
                                .await?,
                            "st_uid",
                        )
                        .await?,
                    &call(world, "os:getuid", Args::default()).await?,
                )
                .await?,
            )));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_user_systemd_socket_ready`
fn user_systemd_socket_ready(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway:_path_exists_safe",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:_user_dbus_socket_path",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_path_exists_safe",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:_user_systemd_private_socket_path",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway:_ensure_user_systemd_env`
fn ensure_user_systemd_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let uid = call(world, "os:getuid", Args::default()).await?;
        let xdg = call(
            world,
            "os:environ.get",
            Args::new([text("XDG_RUNTIME_DIR")]),
        )
        .await?;
        if (!world.is_true(&xdg).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_runtime_dir_is_ours",
                        Args::new([xdg.clone()]),
                    )
                    .await?,
                )
                .await?))
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_runtime_dir_is_ours",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("/run/user/");
                            shown_3 += &shown(world, &uid, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await?
        {
            let new_2 = {
                let mut shown_1 = String::new();
                shown_1.push_str("/run/user/");
                shown_1 += &shown(world, &uid, ' ', "").await?;
                Val::from(shown_1)
            };
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("XDG_RUNTIME_DIR"),
                new_2,
            )
            .await?;
        }
        if !contains(
            world,
            &world.look_up("os:environ").await?,
            &text("DBUS_SESSION_BUS_ADDRESS"),
        )
        .await?
        {
            let bus_path = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.gateway:Path",
                    Args::new([call(
                        world,
                        "os:environ.get",
                        Args::new([text("XDG_RUNTIME_DIR"), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("/run/user/");
                            shown_4 += &shown(world, &uid, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?]),
                )
                .await?,
                &text("bus"),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_path_exists_safe",
                        Args::new([bus_path.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                let new_6 = {
                    let mut shown_5 = String::new();
                    shown_5.push_str("unix:path=");
                    shown_5 += &shown(world, &bus_path, ' ', "").await?;
                    Val::from(shown_5)
                };
                put_item(
                    world,
                    &world.look_up("os:environ").await?,
                    &text("DBUS_SESSION_BUS_ADDRESS"),
                    new_6,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_wait_for_user_dbus_socket`
fn wait_for_user_dbus_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:poll_until",
                    Args::new([
                        world
                            .look_up("hermes_cli.gateway:_user_systemd_socket_ready")
                            .await?,
                        timeout.clone(),
                        Val::Float(0.2),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway:_ensure_user_systemd_env",
            Args::default(),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_wait_for_target_user_bus`
fn wait_for_target_user_bus(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let uid = locals.take("uid");
        let timeout = locals.take("timeout");
        let bus = Shared::of(
            call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("/run/user/");
                    shown_1 += &shown(world, &uid, ' ', "").await?;
                    shown_1.push_str("/bus");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        );
        call(
            world,
            "hermes_cli.gateway:poll_until",
            Args::new([
                world.closure(
                    "hermes_cli.gateway:_wait_for_target_user_bus.<locals>.<lambda>",
                    &[],
                    wait_for_target_user_bus_lambda,
                    vec![],
                    &[("bus", &bus)],
                ),
                timeout.clone(),
                Val::Float(0.2),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_wait_for_target_user_bus.<locals>.<lambda>`
fn wait_for_target_user_bus_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bus = locals.shared("bus");
        Ok(call(
            world,
            "hermes_cli.gateway:_path_exists_safe",
            Args::new([bus.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.gateway:_loginctl_enable_linger`
fn loginctl_enable_linger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let username = locals.take("username");
        call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                text("loginctl"),
                text("enable-linger"),
                username.clone(),
            ])])
            .with("check", Val::Bool(false))
            .with("timeout", Val::Int(30))
            .all_named(
                &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                world,
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.gateway:_completed_process_detail`
fn completed_process_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        world
            .call(
                &{
                    let first_3 = world.get(&result, "stderr").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        {
                            let first_2 = world.get(&result, "stdout").await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("exit ");
                                    shown_1 += &shown(
                                        world,
                                        &world.get(&result, "returncode").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_1)
                                }
                            }
                        }
                    }
                },
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.gateway:_preflight_user_systemd`
fn preflight_user_systemd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auto_enable_linger = locals.take("auto_enable_linger");
        call(
            world,
            "hermes_cli.gateway:_ensure_user_systemd_env",
            Args::default(),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_user_systemd_socket_ready",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let getpass = world.look_up("getpass").await?;
        let username = world.call(&getpass, "getuser", Args::default()).await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:get_systemd_linger_status",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let linger_enabled = part_1;
        let linger_detail = part_2;
        let sudo_hint = {
            let mut shown_3 = String::new();
            shown_3.push_str("  sudo loginctl enable-linger ");
            shown_3 += &shown(world, &username, ' ', "").await?;
            Val::from(shown_3)
        };
        if matches!(linger_enabled.clone(), Val::Bool(true)) {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_wait_for_user_dbus_socket",
                        Args::default().with("timeout", Val::Float(3.0)),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            call(world, "hermes_cli.gateway:_raise_user_systemd_unavailable", Args::new([username.clone()]).with("reason", text("User systemd control sockets are missing even though linger is enabled.")).with("fix_hint", { let mut shown_4 = String::new();
shown_4.push_str("  systemctl start user@");
shown_4 += &shown(world, &call(world, "os:getuid", Args::default()).await?, ' ', "").await?;
shown_4.push_str(".service\n  (may require sudo; try again after the command succeeds)");
Val::from(shown_4) })).await?;
        }
        if world.is_true(&auto_enable_linger).await?
            && world
                .is_true(&call(world, "shutil:which", Args::new([text("loginctl")])).await?)
                .await?
        {
            let mut result = Val::None;
            let mut done_5 = block(async {
                result = call(
                    world,
                    "hermes_cli.gateway:_loginctl_enable_linger",
                    Args::new([username.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        call(
                            world,
                            "hermes_cli.gateway:_raise_user_systemd_unavailable",
                            Args::new([username.clone()])
                                .with("reason", {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("loginctl enable-linger failed (");
                                    shown_7 += &shown(world, &exc, ' ', "").await?;
                                    shown_7.push_str(").");
                                    Val::from(shown_7)
                                })
                                .with("fix_hint", sudo_hint.clone()),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_5, Ok(Flow::Next)) {
                done_5 = block(async {
if equal(world, &world.get(&result, "returncode").await?, &Val::Int(0)).await? {
if world.is_true(&call(world, "hermes_cli.gateway:_wait_for_user_dbus_socket", Args::default().with("timeout", Val::Float(5.0))).await?).await? {
call(world, "builtins:print", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("✓ Enabled linger for ");
shown_8 += &shown(world, &username, ' ', "").await?;
shown_8.push_str(" — user D-Bus now available");
Val::from(shown_8) }])).await?;
return Ok(Flow::Return(Val::None));
}
call(world, "hermes_cli.gateway:_raise_user_systemd_unavailable", Args::new([username.clone()]).with("reason", text("Linger was enabled, but the user D-Bus socket did not appear.")).with("fix_hint", { let mut shown_9 = String::new();
shown_9.push_str("  Log out and log back in, then re-run the command.\n  Or reboot and run: systemctl --user start ");
shown_9 += &shown(world, &call(world, "hermes_cli.gateway:get_service_name", Args::default()).await?, ' ', "").await?;
Val::from(shown_9) })).await?;
}
call(world, "hermes_cli.gateway:_raise_user_systemd_unavailable", Args::new([username.clone()]).with("reason", { let mut shown_10 = String::new();
shown_10.push_str("loginctl enable-linger was denied: ");
shown_10 += &shown(world, &call(world, "hermes_cli.gateway:_completed_process_detail", Args::new([result.clone()])).await?, ' ', "").await?;
Val::from(shown_10) }).with("fix_hint", sudo_hint.clone())).await?;
Ok(Flow::Next)
}).await;
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        call(
            world,
            "hermes_cli.gateway:_raise_user_systemd_unavailable",
            Args::new([username.clone()])
                .with("reason", {
                    let mut shown_11 = String::new();
                    shown_11.push_str("User D-Bus session is not available (");
                    shown_11 += &shown(
                        world,
                        &{
                            let first_12 = linger_detail.clone();
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("linger disabled")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_11.push_str(").");
                    Val::from(shown_11)
                })
                .with("fix_hint", sudo_hint.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_raise_user_systemd_unavailable`
fn raise_user_systemd_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let fix_hint = locals.take("fix_hint");
        let msg = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &reason, ' ', "").await?;
            shown_1.push_str("\n  systemctl --user cannot reach the user D-Bus session in this shell.\n\n  To fix:\n");
            shown_1 += &shown(world, &fix_hint, ' ', "").await?;
            shown_1.push_str("\n\n  Alternative: run the gateway in the foreground (stays up until\n  you exit / close the terminal):\n    hermes gateway run");
            Val::from(shown_1)
        };
        return Err(raised(
            world,
            &call(
                world,
                "hermes_cli.gateway:UserSystemdUnavailableError",
                Args::new([msg.clone()]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.gateway:_systemctl_cmd`
fn systemctl_cmd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if !world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:_ensure_user_systemd_env",
                Args::default(),
            )
            .await?;
        }
        Ok(if world.is_true(&system).await? {
            list(vec![text("systemctl")])
        } else {
            list(vec![text("systemctl"), text("--user")])
        })
    })
}

/// `hermes_cli.gateway:_run_systemctl`
fn run_systemctl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let system = locals.take("system");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:run",
                    Args::new([op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "hermes_cli.gateway:_systemctl_cmd",
                            Args::new([system.clone()]),
                        )
                        .await?,
                        &args_,
                    )
                    .await?])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    let systemctlunavailableerror = world
                        .look_up("hermes_cli.gateway_command_errors:SystemctlUnavailableError")
                        .await?;
                    return Err(raised_from(
                        world,
                        &world
                            .call(&systemctlunavailableerror, "__call__", Args::default())
                            .await?,
                        &Val::None,
                    )
                    .await);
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

/// `hermes_cli.gateway:_service_scope_label`
fn service_scope_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        Ok(if world.is_true(&system).await? {
            text("system")
        } else {
            text("user")
        })
    })
}

/// `hermes_cli.gateway:get_installed_systemd_scopes`
fn get_installed_systemd_scopes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scopes = list(vec![]);
        let seen_paths = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([Val::Bool(false), text("user")]),
                Val::tuple([Val::Bool(true), text("system")]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let system = part_3;
            let label = part_4;
            let unit_path = call(
                world,
                "hermes_cli.gateway:get_systemd_unit_path",
                Args::default().with("system", system.clone()),
            )
            .await?;
            if (!contains(world, &seen_paths, &unit_path).await?)
                && world
                    .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
                    .await?
            {
                world
                    .call(&scopes, "append", Args::new([label.clone()]))
                    .await?;
                world
                    .call(&seen_paths, "add", Args::new([unit_path.clone()]))
                    .await?;
            }
        }
        Ok(scopes.clone())
    })
}

/// `hermes_cli.gateway:has_conflicting_systemd_units`
fn has_conflicting_systemd_units(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:get_installed_systemd_scopes",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_legacy_unit_search_paths`
fn legacy_unit_search_paths(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list(vec![
            Val::tuple([
                Val::Bool(false),
                call(
                    world,
                    "hermes_cli.gateway:user_systemd_unit_dir",
                    Args::default(),
                )
                .await?,
            ]),
            Val::tuple([
                Val::Bool(true),
                world.look_up("hermes_cli.gateway:_SYSTEM_UNIT_DIR").await?,
            ]),
        ]))
    })
}

/// `hermes_cli.gateway:_find_legacy_hermes_units`
fn find_legacy_hermes_units(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let results = list(vec![]);
        let mut name = Val::None;
        let mut unit_path = Val::None;
        let mut text_ = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.gateway:_legacy_unit_search_paths",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let is_system = part_3;
            let base = part_4;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.gateway:_LEGACY_SERVICE_NAMES")
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                name = thing_6;
                unit_path = op(world, Op::Div, &base, &name).await?;
                let mut done_7 = block(async {
                    if !(world
                        .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
                        .await?)
                    {
                        return Ok(Flow::Continue);
                    }
                    text_ = world
                        .call(
                            &unit_path,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8-sig"))
                                .with("errors", text("ignore")),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(
                        world,
                        &error_8,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:PermissionError")?,
                        ]),
                    )
                    .await?
                    {
                        done_7 = block(async {
                            return Ok(Flow::Continue);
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
                if {
                    let mut found_9 = false;
                    let mut each_11 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.gateway:_LEGACY_UNIT_EXECSTART_MARKERS")
                            .await?,
                    )
                    .await?;
                    'search_10: while let Some(thing_12) = each_11.next(world).await? {
                        let marker = thing_12;
                        if (contains(world, &text_, &marker).await?) {
                            found_9 = true;
                            break 'search_10;
                        }
                    }
                    found_9
                } {
                    world
                        .call(
                            &results,
                            "append",
                            Args::new([Val::tuple([
                                name.clone(),
                                unit_path.clone(),
                                is_system.clone(),
                            ])]),
                        )
                        .await?;
                }
            }
        }
        Ok(results.clone())
    })
}

/// `hermes_cli.gateway:has_legacy_hermes_units`
fn has_legacy_hermes_units(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "hermes_cli.gateway:_find_legacy_hermes_units",
                Args::default(),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:print_legacy_unit_warning`
fn print_legacy_unit_warning(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let legacy = call(
            world,
            "hermes_cli.gateway:_find_legacy_hermes_units",
            Args::default(),
        )
        .await?;
        if !world.is_true(&legacy).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:print_warning",
            Args::new([text(
                "Legacy Hermes gateway unit(s) detected from an older install:",
            )]),
        )
        .await?;
        let mut each_1 = Each::of(world, &legacy).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let _name = part_3;
            let path = part_4;
            let is_system = part_5;
            call(
                world,
                "hermes_cli.gateway:print_info",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("    ");
                    shown_6 += &shown(world, &path, ' ', "").await?;
                    shown_6.push_str("  (");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_service_scope_label",
                            Args::new([is_system.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(" scope)");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "  These run alongside the current hermes-gateway service and",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "  cause SIGTERM flap loops — both try to use the same bot token.",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("  Remove them with:")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("    hermes gateway migrate-legacy")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:remove_legacy_hermes_units`
fn remove_legacy_hermes_units(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interactive = locals.take("interactive");
        let dry_run = locals.take("dry_run");
        let legacy = call(
            world,
            "hermes_cli.gateway:_find_legacy_hermes_units",
            Args::default(),
        )
        .await?;
        if !world.is_true(&legacy).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No legacy Hermes gateway units found.")]),
            )
            .await?;
            return Ok(Val::tuple([Val::Int(0), list(vec![])]));
        }
        call(
            world,
            "builtins:print",
            Args::new([text("\nLegacy Hermes gateway unit(s) found:")]),
        )
        .await?;
        let mut each_1 = Each::of(world, &legacy).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let _name = part_3;
            let path = part_4;
            let is_system = part_5;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("  ");
                    shown_6 += &shown(world, &path, ' ', "").await?;
                    shown_6.push_str("  (");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_service_scope_label",
                            Args::new([is_system.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(" scope)");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&dry_run).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("(dry-run — nothing removed)")]),
            )
            .await?;
            return Ok(Val::tuple([
                Val::Int(0),
                list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &legacy).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11, part_12] = unpack(world, &thing_9).await?;
                        let _unused = part_10;
                        let p = part_11;
                        let _unused = part_12;
                        all_7.push(p.clone());
                    }
                    all_7
                }),
            ]));
        }
        if world.is_true(&interactive).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:prompt_yes_no",
                        Args::new([text("Remove these legacy units?"), Val::Bool(true)]),
                    )
                    .await?,
                )
                .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Skipped. Run again with: hermes gateway migrate-legacy",
                )]),
            )
            .await?;
            return Ok(Val::tuple([
                Val::Int(0),
                list({
                    let mut all_13 = Vec::new();
                    let mut each_14 = Each::of(world, &legacy).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let [part_16, part_17, part_18] = unpack(world, &thing_15).await?;
                        let _unused = part_16;
                        let p = part_17;
                        let _unused = part_18;
                        all_13.push(p.clone());
                    }
                    all_13
                }),
            ]));
        }
        let removed = Shared::of(Val::Int(0));
        let remaining = Shared::of(list(vec![]));
        let remove_units = world.closure(
            "hermes_cli.gateway:remove_legacy_hermes_units.<locals>._remove_units",
            &[],
            remove_legacy_hermes_units_remove_units,
            vec![
                Param {
                    name: "units",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "system",
                    kind: "=",
                    default: None,
                },
            ],
            &[("remaining", &remaining), ("removed", &removed)],
        );
        let user_units = list({
            let mut all_19 = Vec::new();
            let mut each_20 = Each::of(world, &legacy).await?;
            while let Some(thing_21) = each_20.next(world).await? {
                let [part_22, part_23, part_24] = unpack(world, &thing_21).await?;
                let n = part_22;
                let p = part_23;
                let is_sys = part_24;
                if !!world.is_true(&is_sys).await? {
                    continue;
                }
                all_19.push(Val::tuple([n.clone(), p.clone()]));
            }
            all_19
        });
        let system_units = list({
            let mut all_25 = Vec::new();
            let mut each_26 = Each::of(world, &legacy).await?;
            while let Some(thing_27) = each_26.next(world).await? {
                let [part_28, part_29, part_30] = unpack(world, &thing_27).await?;
                let n = part_28;
                let p = part_29;
                let is_sys = part_30;
                if !world.is_true(&is_sys).await? {
                    continue;
                }
                all_25.push(Val::tuple([n.clone(), p.clone()]));
            }
            all_25
        });
        if world.is_true(&user_units).await? {
            world
                .call(
                    &remove_units,
                    "__call__",
                    Args::new([user_units.clone()]).with("system", Val::Bool(false)),
                )
                .await?;
        }
        if world.is_true(&system_units).await? {
            if !equal(
                world,
                &call(world, "os:geteuid", Args::default()).await?,
                &Val::Int(0),
            )
            .await?
            {
                call(world, "builtins:print", Args::default()).await?;
                call(
                    world,
                    "hermes_cli.gateway:print_warning",
                    Args::new([text("System-scope legacy units require root to remove.")]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway:print_info",
                    Args::new([text("  Re-run with: sudo hermes gateway migrate-legacy")]),
                )
                .await?;
                world
                    .call(
                        &remaining.get(),
                        "extend",
                        Args::new([list({
                            let mut all_31 = Vec::new();
                            let mut each_32 = Each::of(world, &system_units).await?;
                            while let Some(thing_33) = each_32.next(world).await? {
                                let [part_34, part_35] = unpack(world, &thing_33).await?;
                                let _unused = part_34;
                                let path_2 = part_35;
                                all_31.push(path_2.clone());
                            }
                            all_31
                        })]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &remove_units,
                        "__call__",
                        Args::new([system_units.clone()]).with("system", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&remaining.get()).await? {
            call(
                world,
                "hermes_cli.gateway:print_warning",
                Args::new([{
                    let mut shown_36 = String::new();
                    shown_36 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([remaining.get()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_36.push_str(" legacy unit(s) still present — see messages above.");
                    Val::from(shown_36)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "hermes_cli.gateway:print_success",
                Args::new([{
                    let mut shown_37 = String::new();
                    shown_37.push_str("Removed ");
                    shown_37 += &shown(world, &removed.get(), ' ', "").await?;
                    shown_37.push_str(" legacy unit(s).");
                    Val::from(shown_37)
                }]),
            )
            .await?;
        }
        Ok(Val::tuple([removed.get(), remaining.get()]))
    })
}

/// `hermes_cli.gateway:remove_legacy_hermes_units.<locals>._remove_units`
fn remove_legacy_hermes_units_remove_units(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let units = locals.take("units");
        let system = locals.take("system");
        let remaining = locals.shared("remaining");
        let _removed = locals.shared("removed");
        let mut action = Val::None;
        let mut timeout = Val::None;
        let mut result = Val::None;
        let mut e = Val::None;
        let mut each_1 = Each::of(world, &units).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let path = part_4;
            let mut stopped = Val::Bool(false);
            let mut done_5 = block(async {
                let mut each_6 = Each::of(
                    world,
                    &Val::tuple([
                        Val::tuple([text("stop"), Val::Int(90)]),
                        Val::tuple([text("disable"), Val::Int(30)]),
                    ]),
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    action = part_8;
                    timeout = part_9;
                    result = call(
                        world,
                        "hermes_cli.gateway:_run_systemctl",
                        Args::new([list(vec![action.clone(), name.clone()])])
                            .with("system", system.clone())
                            .with("check", Val::Bool(false))
                            .with("timeout", timeout.clone()),
                    )
                    .await?;
                    if world
                        .is_true(&world.get(&result, "returncode").await?)
                        .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([{
                                    let mut shown_10 = String::new();
                                    shown_10.push_str("systemctl ");
                                    shown_10 += &shown(world, &action, ' ', "").await?;
                                    shown_10.push_str(" ");
                                    shown_10 += &shown(world, &name, ' ', "").await?;
                                    shown_10.push_str(" exited with status ");
                                    shown_10 += &shown(
                                        world,
                                        &world.get(&result, "returncode").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_10)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    stopped = Val::Bool(true);
                }
                world
                    .call(
                        &path,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  ✓ Removed ");
                        shown_11 += &shown(world, &path, ' ', "").await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
                _removed.set(change(world, Op::Add, &_removed.get(), &Val::Int(1)).await?);
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_5 {
                let error_12 = error_12.clone();
                if takes(
                    world,
                    &error_12,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:RuntimeError")?,
                        world.look_up("subprocess:SubprocessError").await?,
                    ]),
                )
                .await?
                {
                    e = Val::from(error_12.clone());
                    done_5 = block(async {
call(world, "builtins:print", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("  ⚠ Could not remove ");
shown_13 += &shown(world, &path, ' ', "").await?;
shown_13.push_str(": ");
shown_13 += &shown(world, &e, ' ', "").await?;
Val::from(shown_13) }])).await?;
world.call(&remaining.get(), "append", Args::new([path.clone()])).await?;
if world.is_true(&stopped).await? {
call(world, "builtins:print", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("    It was stopped; if no other gateway runs, start it again with: systemctl ");
shown_14 += &shown(world, &if world.is_true(&system).await? { text("") } else { text("--user ") }, ' ', "").await?;
shown_14.push_str("start ");
shown_14 += &shown(world, &name, ' ', "").await?;
Val::from(shown_14) }])).await?;
}
Ok(Flow::Next)
}).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let scope_15 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:RuntimeError")?,
                world.look_up("subprocess:SubprocessError").await?,
            ]),
        )
        .await?;
        enter(world, &scope_15).await?;
        let done_16 = block(async {
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("daemon-reload")])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(false))
                    .with("timeout", Val::Int(30)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_15, done_16).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:print_systemd_scope_conflict_warning`
fn print_systemd_scope_conflict_warning(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scopes = call(
            world,
            "hermes_cli.gateway:get_installed_systemd_scopes",
            Args::default(),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([scopes.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:print_warning",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Both user and system gateway services are installed (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&text(" + "), "join", Args::new([scopes.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(").");
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "  This is confusing and can make start/stop/status behavior ambiguous.",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "  Default gateway commands target the user service unless you pass --system.",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("  Keep one of these:")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("    hermes gateway uninstall")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("    sudo hermes gateway uninstall --system")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:refuses_container_user_scope_install`
fn refuses_container_user_scope_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if world.is_true(&system).await?
            || !(world
                .is_true(&call(world, "hermes_cli.gateway:is_container", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway:print_error",
            Args::new([text(
                "Refusing to install a user-scope systemd gateway service inside a container.",
            )]),
        )
        .await?;
        call(world, "hermes_cli.gateway:_print_info_lines", Args::new([text("The unit file and its enable symlink would be written to the home directory, which is"), text("commonly the host's own home bind-mounted in — the host's user manager then enables and"), text("starts the same unit, so a second gateway polls the same bot token outside the container"), text("(Telegram: 'Conflict: terminated by other getUpdates request')."), text(""), text("  hermes gateway run                                # run as the container's main process"), text("  docker run --restart unless-stopped ...           # container restart policy"), text(""), text("If systemd manages this container (systemd as PID 1), install an isolated system service instead:"), text("  sudo hermes gateway install --system --run-as-user <user>")])).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_require_root_for_system_service`
fn require_root_for_system_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        if !equal(
            world,
            &call(world, "os:geteuid", Args::default()).await?,
            &Val::Int(0),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:SystemScopeRequiresRootError",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("System gateway ");
                            shown_1 += &shown(world, &action, ' ', "").await?;
                            shown_1.push_str(" requires root. Re-run with sudo.");
                            Val::from(shown_1)
                        },
                        action.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_system_service_identity`
fn system_service_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_as_user = locals.take("run_as_user");
        let getpass = world.look_up("getpass").await?;
        let username = world
            .call(
                &{
                    let first_4 = run_as_user.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        {
                            let first_3 =
                                call(world, "os:getenv", Args::new([text("SUDO_USER")])).await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                {
                                    let first_2 =
                                        call(world, "os:getenv", Args::new([text("USER")])).await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        {
                                            let first_1 = call(
                                                world,
                                                "os:getenv",
                                                Args::new([text("LOGNAME")]),
                                            )
                                            .await?;
                                            if world.is_true(&first_1).await? {
                                                first_1
                                            } else {
                                                world
                                                    .call(&getpass, "getuser", Args::default())
                                                    .await?
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&username).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "Could not determine which user the gateway service should run as",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &username, &text("root")).await?) && !world.is_true(&run_as_user).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Refusing to install the gateway system service as root; pass --run-as-user root to override (e.g. in LXC containers)")])).await?).await);
        }
        call(
            world,
            "hermes_cli.gateway:account_identity",
            Args::new([username.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_read_systemd_user_from_unit`
fn read_systemd_user_from_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:unit_service_user",
                Args::new([unit_path.clone()]),
            )
            .await?,
        )
        .await?;
        let readable = part_1;
        let user = part_2;
        Ok(if world.is_true(&readable).await? {
            user.clone()
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway:_default_system_service_user`
fn default_system_service_user(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                call(world, "os:getenv", Args::new([text("SUDO_USER")])).await?,
                call(world, "os:getenv", Args::new([text("USER")])).await?,
                call(world, "os:getenv", Args::new([text("LOGNAME")])).await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut candidate = thing_2;
            candidate = world
                .call(
                    &{
                        let first_3 = candidate.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&candidate).await?
                && (!equal(world, &candidate, &text("root")).await?)
            {
                return Ok(candidate.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:prompt_linux_gateway_install_scope`
fn prompt_linux_gateway_install_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_root = Val::Bool(
            equal(
                world,
                &call(world, "os:geteuid", Args::default()).await?,
                &Val::Int(0),
            )
            .await?,
        );
        let options = list(vec![text(
            "User service (no sudo; best for laptops/dev boxes; may need linger after logout)",
        )]);
        let values = list(vec![text("user")]);
        if world.is_true(&is_root).await? {
            world
                .call(
                    &options,
                    "append",
                    Args::new([text(
                        "System service (starts on boot; runs as your chosen user)",
                    )]),
                )
                .await?;
            world
                .call(&values, "append", Args::new([text("system")]))
                .await?;
        }
        world
            .call(
                &options,
                "append",
                Args::new([text("Skip service install for now")]),
            )
            .await?;
        world
            .call(&values, "append", Args::new([Val::None]))
            .await?;
        let choice = call(
            world,
            "hermes_cli.gateway:prompt_choice",
            Args::new([
                text("  Choose how the gateway should run in the background:"),
                options.clone(),
            ])
            .with("default", Val::Int(0)),
        )
        .await?;
        if !world.is_true(&is_root).await? && (equal(world, &choice, &Val::Int(0)).await?) {
            call(world, "hermes_cli.gateway:print_info", Args::new([text("  Tip: for a boot-time system service, re-run setup as root (e.g. from a root shell or `sudo -i`).")])).await?;
        }
        item(world, &values, &choice).await
    })
}

/// `hermes_cli.gateway:install_linux_gateway_from_setup`
fn install_linux_gateway_from_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let enable_on_startup = locals.take("enable_on_startup");
        let scope = call(
            world,
            "hermes_cli.gateway:prompt_linux_gateway_install_scope",
            Args::default(),
        )
        .await?;
        if scope.is_none() {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        if equal(world, &scope, &text("system")).await? {
            let mut run_as_user = call(
                world,
                "hermes_cli.gateway:_default_system_service_user",
                Args::default(),
            )
            .await?;
            if !equal(
                world,
                &call(world, "os:geteuid", Args::default()).await?,
                &Val::Int(0),
            )
            .await?
            {
                call(world, "hermes_cli.gateway:print_warning", Args::new([text("  System service install requires root. Re-run setup from a root shell, or install a user service instead: hermes gateway install")])).await?;
                return Ok(Val::tuple([scope.clone(), Val::Bool(false)]));
            }
            while !world.is_true(&run_as_user).await? {
                run_as_user = world
                    .call(
                        &{
                            let first_1 = call(
                                world,
                                "hermes_cli.gateway:prompt",
                                Args::new([text(
                                    "  Run the system gateway service as which user?",
                                )])
                                .with("default", text("")),
                            )
                            .await?;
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
                if !world.is_true(&run_as_user).await? {
                    call(
                        world,
                        "hermes_cli.gateway:print_error",
                        Args::new([text("  Enter a username.")]),
                    )
                    .await?;
                }
            }
            call(
                world,
                "hermes_cli.gateway:systemd_install",
                Args::default()
                    .with("force", force.clone())
                    .with("system", Val::Bool(true))
                    .with("run_as_user", run_as_user.clone())
                    .with("enable_on_startup", enable_on_startup.clone()),
            )
            .await?;
            return Ok(Val::tuple([scope.clone(), Val::Bool(true)]));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:refuses_container_user_scope_install",
                    Args::default().with("system", Val::Bool(false)),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([scope.clone(), Val::Bool(false)]));
        }
        call(
            world,
            "hermes_cli.gateway:systemd_install",
            Args::default()
                .with("force", force.clone())
                .with("system", Val::Bool(false))
                .with("enable_on_startup", enable_on_startup.clone()),
        )
        .await?;
        Ok(Val::tuple([scope.clone(), Val::Bool(true)]))
    })
}

/// `hermes_cli.gateway:get_systemd_linger_status`
fn get_systemd_linger_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut username = locals.take("username");
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_termux", Args::default()).await?)
            .await?
        {
            return Ok(Val::tuple([Val::None, text("not supported in Termux")]));
        }
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
            .await?)
        {
            return Ok(Val::tuple([
                Val::None,
                text("not supported on this platform"),
            ]));
        }
        if !(world
            .is_true(&call(world, "shutil:which", Args::new([text("loginctl")])).await?)
            .await?)
        {
            return Ok(Val::tuple([Val::None, text("loginctl not found")]));
        }
        if username.is_none() {
            username = {
                let first_1 = call(world, "os:getenv", Args::new([text("USER")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(world, "os:getenv", Args::new([text("LOGNAME")])).await?
                }
            };
        }
        if !world.is_true(&username).await? {
            let mut done_2 = block(async {
                let pwd = world.look_up("pwd").await?;
                username = world
                    .get(
                        &world
                            .call(
                                &pwd,
                                "getpwuid",
                                Args::new([call(world, "os:getuid", Args::default()).await?]),
                            )
                            .await?,
                        "pw_name",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            Val::None,
                            text("could not determine current user"),
                        ])));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut result = Val::None;
        let mut done_4 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("loginctl"),
                    text("show-user"),
                    username.clone(),
                    text("--property=Linger"),
                    text("--value"),
                ])])
                .with("check", Val::Bool(false))
                .with("timeout", Val::Int(10))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_5.clone());
                done_4 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::None,
                        call(world, "builtins:str", Args::new([e.clone()])).await?,
                    ])));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, {
                let first_6 = call(
                    world,
                    "hermes_cli.gateway:_completed_process_detail",
                    Args::new([result.clone()]),
                )
                .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("loginctl query failed")
                }
            }]));
        }
        let value = world
            .call(
                &world
                    .call(
                        &{
                            let first_7 = world.get(&result, "stdout").await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &set(world, vec![text("yes"), text("true"), text("1")]).await?,
            &value,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(true), text("")]));
        }
        if contains(
            world,
            &set(world, vec![text("no"), text("false"), text("0")]).await?,
            &value,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), text("")]));
        }
        Ok(Val::tuple([Val::None, {
            let mut shown_8 = String::new();
            shown_8.push_str("unexpected loginctl output: ");
            shown_8 += &shown(
                world,
                &{
                    let first_9 = value.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        text("<empty>")
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_8)
        }]))
    })
}

/// `hermes_cli.gateway:get_launchd_plist_path`
fn get_launchd_plist_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pwd = world.look_up("pwd").await?;
        let suffix = call(world, "hermes_cli.gateway:_profile_suffix", Args::default()).await?;
        let name = if world.is_true(&suffix).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("ai.hermes.gateway-");
                shown_1 += &shown(world, &suffix, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("ai.hermes.gateway")
        };
        let mut home = Val::None;
        let mut done_2 = block(async {
            home = call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([world
                    .get(
                        &world
                            .call(
                                &pwd,
                                "getpwuid",
                                Args::new([call(world, "os:getuid", Args::default()).await?]),
                            )
                            .await?,
                        "pw_dir",
                    )
                    .await?]),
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
                &Val::tuple([
                    world.name("builtins:KeyError")?,
                    world.name("builtins:ImportError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    let get_real_home = world.look_up("hermes_constants:get_real_home").await?;
                    home = call(
                        world,
                        "hermes_cli.gateway:Path",
                        Args::new([world
                            .call(&get_real_home, "__call__", Args::default())
                            .await?]),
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
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("Library")).await?,
                &text("LaunchAgents"),
            )
            .await?,
            &{
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &name, ' ', "").await?;
                shown_4.push_str(".plist");
                Val::from(shown_4)
            },
        )
        .await
    })
}

/// `hermes_cli.gateway:launchd_gateway_labels_for_install`
fn launchd_gateway_labels_for_install(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let list_profiles = world.look_up("hermes_cli.profiles:list_profiles").await?;
        let profile_id_re = world.look_up("hermes_constants:PROFILE_ID_RE").await?;
        let root_label = list(vec![]);
        let profile_labels = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(&list_profiles, "__call__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let profile = thing_2;
            if world
                .is_true(&world.get(&profile, "is_default").await?)
                .await?
            {
                world
                    .call(
                        &root_label,
                        "append",
                        Args::new([text("ai.hermes.gateway")]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &world
                        .call(
                            &profile_id_re,
                            "match",
                            Args::new([world.get(&profile, "name").await?]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &profile_labels,
                        "append",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("ai.hermes.gateway-");
                            shown_3 +=
                                &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
            }
        }
        op(
            world,
            Op::Add,
            &root_label,
            &call(
                world,
                "builtins:sorted",
                Args::new([profile_labels.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.gateway:legacy_launchd_labels_for_install`
fn legacy_launchd_labels_for_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude = locals.take("exclude");
        let plistlib = world.look_up("plistlib").await?;
        let pwd = world.look_up("pwd").await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let mut home = Val::None;
        let mut root = Val::None;
        let mut done_1 = block(async {
            home = call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([world
                    .get(
                        &world
                            .call(
                                &pwd,
                                "getpwuid",
                                Args::new([call(world, "os:getuid", Args::default()).await?]),
                            )
                            .await?,
                        "pw_dir",
                    )
                    .await?]),
            )
            .await?;
            root = world
                .call(
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    "resolve",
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
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let agents_dir = op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("Library")).await?,
            &text("LaunchAgents"),
        )
        .await?;
        if !(world
            .is_true(&world.call(&agents_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let excluded = call(world, "builtins:set", Args::new([exclude.clone()])).await?;
        let labels = call(world, "builtins:set", Args::default()).await?;
        let mut data = Val::None;
        let mut label = Val::None;
        let mut pinned = Val::None;
        let mut rel = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &agents_dir,
                        "glob",
                        Args::new([text("ai.hermes.gateway*.plist")]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let plist_path = thing_4;
            let mut done_5 = block(async {
                data = world
                    .call(
                        &plistlib,
                        "loads",
                        Args::new([world
                            .call(&plist_path, "read_bytes", Args::default())
                            .await?]),
                    )
                    .await?;
                label = item(world, &data, &text("Label")).await?;
                pinned = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:Path",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([item(
                                            world,
                                            &item(world, &data, &text("EnvironmentVariables"))
                                                .await?,
                                            &text("HERMES_HOME"),
                                        )
                                        .await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?;
                rel = world
                    .get(
                        &world
                            .call(&pinned, "relative_to", Args::new([root.clone()]))
                            .await?,
                        "parts",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !(world
                .is_instance(&label, &world.name("builtins:str")?)
                .await?)
                || (contains(world, &excluded, &label).await?)
                || !(world
                    .is_true(
                        &world
                            .call(&label, "startswith", Args::new([text("ai.hermes.gateway")]))
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            if !world.is_true(&rel).await?
                || ((equal(
                    world,
                    &call(world, "builtins:len", Args::new([rel.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &rel, &Val::Int(0)).await?,
                        &text("profiles"),
                    )
                    .await?))
            {
                world
                    .call(&labels, "add", Args::new([label.clone()]))
                    .await?;
            }
        }
        call(world, "builtins:sorted", Args::new([labels.clone()])).await
    })
}

/// `hermes_cli.gateway:get_python_path`
fn get_python_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolve_store_python = world
            .look_up("hermes_cli._launchers:resolve_store_python")
            .await?;
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(
                        &resolve_store_python,
                        "__call__",
                        Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.look_up("sys:executable").await?
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_build_user_local_paths`
fn build_user_local_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let path_entries = locals.take("path_entries");
        let candidates = list(vec![
            call(
                world,
                "builtins:str",
                Args::new([op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &home, &text(".local")).await?,
                    &text("bin"),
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
                    &op(world, Op::Div, &home, &text(".cargo")).await?,
                    &text("bin"),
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
                    &op(world, Op::Div, &home, &text("go")).await?,
                    &text("bin"),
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
                    &op(world, Op::Div, &home, &text(".npm-global")).await?,
                    &text("bin"),
                )
                .await?]),
            )
            .await?,
        ]);
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &candidates).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !((!contains(world, &path_entries, &p).await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &call(world, "hermes_cli.gateway:Path", Args::new([p.clone()]))
                                        .await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway:_build_wsl_interop_paths`
fn build_wsl_interop_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_entries = locals.take("path_entries");
        if !(world
            .is_true(&call(world, "hermes_cli.gateway:is_wsl", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut candidates = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("powershell.exe"),
                text("cmd.exe"),
                text("explorer.exe"),
                text("wsl.exe"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let executable = thing_2;
            let resolved = call(world, "shutil:which", Args::new([executable.clone()])).await?;
            if world.is_true(&resolved).await? {
                world
                    .call(
                        &candidates,
                        "append",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .get(
                                    &call(
                                        world,
                                        "hermes_cli.gateway:Path",
                                        Args::new([resolved.clone()]),
                                    )
                                    .await?,
                                    "parent",
                                )
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        candidates = change(
            world,
            Op::Add,
            &candidates,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple([
                        text("/mnt/c/WINDOWS/system32"),
                        text("/mnt/c/WINDOWS"),
                        text("/mnt/c/WINDOWS/System32/Wbem"),
                        text("/mnt/c/WINDOWS/System32/WindowsPowerShell/v1.0/"),
                        text("/mnt/c/WINDOWS/System32/OpenSSH/"),
                    ]),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let entry_2 = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway:Path",
                                        Args::new([entry_2.clone()]),
                                    )
                                    .await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(entry_2.clone());
                }
                all_3
            }),
        )
        .await?;
        let result = list(vec![]);
        let seen = call(world, "builtins:set", Args::new([path_entries.clone()])).await?;
        let mut each_6 = Each::of(world, &candidates).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let entry = thing_7;
            if world.is_true(&entry).await? && (!contains(world, &seen, &entry).await?) {
                world.call(&seen, "add", Args::new([entry.clone()])).await?;
                world
                    .call(&result, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.gateway:_remap_path_for_user`
fn remap_path_for_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let target_home_dir = locals.take("target_home_dir");
        let current_home = world
            .call(
                &world.look_up("hermes_cli.gateway:Path").await?,
                "home",
                Args::default(),
            )
            .await?;
        let p = world
            .call(
                &call(world, "hermes_cli.gateway:Path", Args::new([path.clone()])).await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            let relative = world
                .call(&p, "relative_to", Args::new([current_home.clone()]))
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.gateway:Path",
                            Args::new([target_home_dir.clone()]),
                        )
                        .await?,
                        &relative,
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([p.clone()])).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_installed_unit_ld_library_path`
fn installed_unit_ld_library_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway:_unit_environment_value",
                Args::new([
                    call(
                        world,
                        "hermes_cli.gateway:get_systemd_unit_path",
                        Args::default().with("system", system.clone()),
                    )
                    .await?,
                    text("LD_LIBRARY_PATH"),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

/// `hermes_cli.gateway:_ld_library_path_line`
fn ld_library_path_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.shared("system");
        let target_home_dir = locals.take("target_home_dir");
        let mut components = call(
            world,
            "hermes_cli.gateway:durable_ld_library_path",
            Args::new([
                call(
                    world,
                    "os:environ.get",
                    Args::new([text("LD_LIBRARY_PATH"), text("")]),
                )
                .await?,
                world.closure(
                    "hermes_cli.gateway:_ld_library_path_line.<locals>.<lambda>",
                    &[],
                    ld_library_path_line_lambda,
                    vec![],
                    &[("system", &system)],
                ),
            ]),
        )
        .await?;
        if !target_home_dir.is_none() {
            components = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &components).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let p = thing_3;
                    all_1.push(
                        call(
                            world,
                            "hermes_cli.gateway:_remap_path_for_user",
                            Args::new([p.clone(), target_home_dir.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            });
        }
        Ok(if world.is_true(&components).await? {
            call(
                world,
                "hermes_cli.gateway:_systemd_env_line",
                Args::new([
                    text("LD_LIBRARY_PATH"),
                    world
                        .call(&text(":"), "join", Args::new([components.clone()]))
                        .await?,
                ]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.gateway:_ld_library_path_line.<locals>.<lambda>`
fn ld_library_path_line_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.shared("system");
        Ok(call(
            world,
            "hermes_cli.gateway:_installed_unit_ld_library_path",
            Args::new([system.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.gateway:_hermes_home_for_target_user`
fn hermes_home_for_target_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_home_dir = locals.take("target_home_dir");
        let current_hermes_raw = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_HOME"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let current_hermes = if world.is_true(&current_hermes_raw).await? {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway:Path",
                        Args::new([current_hermes_raw.clone()]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?
        } else {
            call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?
        };
        let current_default = op(
            world,
            Op::Div,
            &world
                .call(
                    &world.look_up("hermes_cli.gateway:Path").await?,
                    "home",
                    Args::default(),
                )
                .await?,
            &text(".hermes"),
        )
        .await?;
        let target_default = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([target_home_dir.clone()]),
            )
            .await?,
            &text(".hermes"),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([op(
                        world,
                        Op::Div,
                        &target_default,
                        &world
                            .call(
                                &current_hermes,
                                "relative_to",
                                Args::new([current_default.clone()]),
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([current_hermes.clone()])).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_build_service_path_dirs`
fn build_service_path_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut project_root = locals.take("project_root");
        if project_root.is_none() {
            project_root = world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?;
        }
        let is_dir = world.closure(
            "hermes_cli.gateway:_build_service_path_dirs.<locals>._is_dir",
            &[],
            build_service_path_dirs_is_dir,
            vec![Param {
                name: "path",
                kind: "",
                default: None,
            }],
            &[],
        );
        let candidates = list(vec![]);
        let hermes_home =
            call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?;
        let extras = Val::tuple([
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &project_root, &text("node_modules")).await?,
                &text(".bin"),
            )
            .await?,
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &hermes_home, &text("node")).await?,
                &text("bin"),
            )
            .await?,
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &hermes_home, &text("node_modules")).await?,
                &text(".bin"),
            )
            .await?,
        ]);
        let mut each_1 = Each::of(world, &extras).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let extra = thing_2;
            if world
                .is_true(
                    &world
                        .call(&is_dir, "__call__", Args::new([extra.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &candidates,
                        "append",
                        Args::new([call(world, "builtins:str", Args::new([extra.clone()])).await?]),
                    )
                    .await?;
            }
        }
        Ok(candidates.clone())
    })
}

/// `hermes_cli.gateway:_build_service_path_dirs.<locals>._is_dir`
fn build_service_path_dirs_is_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&path, "is_dir", Args::default()).await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_stable_service_working_dir`
fn stable_service_working_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let home = call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?;
            if world.is_true(&home).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &call(world, "hermes_cli.gateway:Path", Args::new([home.clone()]))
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
                        Args::new([world
                            .call(
                                &call(world, "hermes_cli.gateway:Path", Args::new([home.clone()]))
                                    .await?,
                                "resolve",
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
        call(
            world,
            "builtins:str",
            Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_systemd_watchdog_seconds`
fn systemd_watchdog_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let uid = locals.take("uid");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway:coerce_systemd_watchdog_seconds",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway:gateway_service_owner")
                                .await?,
                            "watchdog_setting",
                            Args::new([
                                hermes_home.clone(),
                                uid.clone(),
                                world
                                    .look_up("hermes_cli.gateway:load_gateway_config")
                                    .await?,
                            ]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text(
                                "Could not resolve effective systemd watchdog configuration",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_pm_managed_node_dirs`
fn pm_managed_node_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let facts = world.look_up("pm.lock:Facts").await?;
        let store = op(
            world,
            Op::Div,
            &call(world, "hermes_cli.gateway:Path", Args::new([home.clone()])).await?,
            &text("tools"),
        )
        .await?;
        let facts_2 = world
            .call(
                &facts,
                "__call__",
                Args::new([op(world, Op::Div, &store, &text("facts.json")).await?]),
            )
            .await?;
        let dirs = list(vec![]);
        let mut value = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text("node"), text("npm"), text("npx")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let mut each_3 = Each::of(world, &{
                let first_5 = world
                    .call(
                        &world
                            .call(
                                &facts_2,
                                "env_for",
                                Args::new([name.clone(), store.clone()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("PATH")]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                value = thing_4;
                if world.is_true(&value).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway:Path",
                                        Args::new([value.clone()]),
                                    )
                                    .await?,
                                    "is_dir",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &dirs,
                            "append",
                            Args::new([
                                call(world, "builtins:str", Args::new([value.clone()])).await?
                            ]),
                        )
                        .await?;
                }
            }
        }
        Ok(dirs.clone())
    })
}

/// `hermes_cli.gateway:_append_node_dir_for_service`
fn append_node_dir_for_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_entries = locals.take("path_entries");
        let hermes_root = locals.take("hermes_root");
        let home = if !hermes_root.is_none() {
            call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([hermes_root.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([
                    call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                ]),
            )
            .await?
        };
        let mut managed_dirs = Val::None;
        let mut done_1 = block(async {
            managed_dirs = call(
                world,
                "hermes_cli.gateway:_pm_managed_node_dirs",
                Args::new([home.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    managed_dirs = list(vec![]);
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
        let mut entry = Val::None;
        let mut each_3 = Each::of(world, &managed_dirs).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            entry = thing_4;
            if !contains(world, &path_entries, &entry).await? {
                world
                    .call(&path_entries, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        if world.is_true(&managed_dirs).await? {
            return Ok(Val::None);
        }
        let hermes_managed_node_tree_present = world
            .look_up("hermes_constants:hermes_managed_node_tree_present")
            .await?;
        let iter_hermes_node_dirs = world
            .look_up("hermes_constants:iter_hermes_node_dirs")
            .await?;
        let managed_node_present = world
            .call(
                &hermes_managed_node_tree_present,
                "__call__",
                Args::new([hermes_root.clone()]),
            )
            .await?;
        let mut present = Val::None;
        let mut each_5 = Each::of(
            world,
            &if world.is_true(&managed_node_present).await? {
                world
                    .call(
                        &iter_hermes_node_dirs,
                        "__call__",
                        Args::new([hermes_root.clone()]),
                    )
                    .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let directory = thing_6;
            entry = call(world, "builtins:str", Args::new([directory.clone()])).await?;
            let mut done_7 = block(async {
                present = world.call(&directory, "is_dir", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                    done_7 = block(async {
                        present = Val::Bool(false);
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
            if world.is_true(&present).await? && (!contains(world, &path_entries, &entry).await?) {
                world
                    .call(&path_entries, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_systemd_command`
fn systemd_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        world
            .call(
                &text(" "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &argv).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let part = thing_3;
                        all_1.push(
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &text("\""),
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &world
                                                        .call(
                                                            &world
                                                                .call(
                                                                    &part,
                                                                    "replace",
                                                                    Args::new([
                                                                        text("\\"),
                                                                        text("\\\\"),
                                                                    ]),
                                                                )
                                                                .await?,
                                                            "replace",
                                                            Args::new([text("\""), text("\\\"")]),
                                                        )
                                                        .await?,
                                                    "replace",
                                                    Args::new([text("%"), text("%%")]),
                                                )
                                                .await?,
                                            "replace",
                                            Args::new([text("$"), text("$$")]),
                                        )
                                        .await?,
                                )
                                .await?,
                                &text("\""),
                            )
                            .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `hermes_cli.gateway:_prepare_service_launcher`
fn prepare_service_launcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let run_as_user = locals.take("run_as_user");
        let entry_points = world.look_up("hermes_cli._launchers:ENTRY_POINTS").await?;
        let ensure_install_launchers = world
            .look_up("hermes_cli._launchers:ensure_install_launchers")
            .await?;
        let publishes_service_launcher = world
            .look_up("hermes_cli._launchers:publishes_service_launcher")
            .await?;
        let service_launcher_scope = world
            .look_up("hermes_cli.gateway_launcher_viability:service_launcher_scope")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &service_launcher_scope,
                    "__call__",
                    Args::default()
                        .with("system", system.clone())
                        .with("run_as_user", run_as_user.clone()),
                )
                .await?,
        )
        .await?;
        let mut root = part_1;
        let home = part_2;
        let owner = part_3;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        let done_4 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &publishes_service_launcher,
                            "__call__",
                            Args::new([root.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut checked = Val::None;
            if {
                checked = world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_writes")
                            .await?,
                        "launcher_root",
                        Args::new([root.clone(), owner.clone()]),
                    )
                    .await?;
                checked.clone()
            }
            .is_none()
            {
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway:gateway_service_writes")
                                .await?,
                            "keep_account_launcher",
                            Args::new([root.clone(), item(world, &owner, &Val::Int(1)).await?]),
                        )
                        .await?,
                ));
            }
            let [part_5, part_6] = unpack(world, &checked).await?;
            root = part_5;
            let local = part_6;
            if !owner.is_none()
                && (!equal(
                    world,
                    &item(world, &owner, &Val::Int(0)).await?,
                    &call(world, "os:geteuid", Args::default()).await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_writes")
                            .await?,
                        "open_launcher_dirs",
                        Args::new([root.clone(), local.clone(), owner.clone()]),
                    )
                    .await?;
            }
            let paths = world
                .call(
                    &ensure_install_launchers,
                    "__call__",
                    Args::new([root.clone(), local.clone()]),
                )
                .await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([paths.clone()])).await?,
                &call(world, "builtins:len", Args::new([entry_points.clone()])).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Could not publish the gateway installation launcher")]),
                    )
                    .await?,
                )
                .await);
            }
            if !owner.is_none()
                && (equal(
                    world,
                    &item(world, &owner, &Val::Int(0)).await?,
                    &call(world, "os:geteuid", Args::default()).await?,
                )
                .await?)
            {
                let mut ids = Val::None;
                if {
                    ids = call(
                        world,
                        "hermes_cli.gateway:account_ids",
                        Args::new([item(world, &owner, &Val::Int(1)).await?]),
                    )
                    .await?;
                    ids.clone()
                }
                .is_none()
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("Not publishing the gateway launcher: ");
                                shown_7 += &shown(
                                    world,
                                    &item(world, &owner, &Val::Int(1)).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_7.push_str(" has no account on this host.");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                let mut each_8 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_10 = Vec::new();
                        all_10.push(op(world, Op::Div, &root, &text(".hermes")).await?);
                        all_10.push(local.clone());
                        all_10.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "builtins:map",
                                        Args::new([
                                            world.look_up("hermes_cli.gateway:Path").await?,
                                            paths.clone(),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_10
                    }),
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let path = thing_9;
                    call(
                        world,
                        "os:chown",
                        Args::new([
                            path.clone(),
                            item(world, &owner, &Val::Int(0)).await?,
                            item(world, &ids, &Val::Int(2)).await?,
                        ]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        let end_11 = block(async {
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
        match end_11 {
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

/// `hermes_cli.gateway:generate_systemd_unit`
fn generate_systemd_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let run_as_user = locals.take("run_as_user");
        let installation_command = world
            .look_up("hermes_cli._launchers:installation_command")
            .await?;
        let mut python_path =
            call(world, "hermes_cli.gateway:get_python_path", Args::default()).await?;
        let mut working_dir = call(
            world,
            "hermes_cli.gateway:_stable_service_working_dir",
            Args::default(),
        )
        .await?;
        let mut project_root = world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?;
        let mut path_entries = call(
            world,
            "hermes_cli.gateway:_build_service_path_dirs",
            Args::default(),
        )
        .await?;
        if !world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:_append_node_dir_for_service",
                Args::new([path_entries.clone()]),
            )
            .await?;
        }
        let restart_timeout = call(
            world,
            "hermes_cli.gateway:resolve_systemd_timeout_stop_sec",
            Args::new([
                call(
                    world,
                    "hermes_cli.gateway:_get_restart_drain_timeout",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway:_get_cron_drain_timeout",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        let mut uid = Val::None;
        let mut hermes_home = Val::None;
        let mut profile_arg = Val::None;
        let mut user_home = Val::None;
        let mut identity = Val::None;
        let mut extra_env = Val::None;
        if world.is_true(&system).await? {
            let [part_1, part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:_system_service_identity",
                    Args::new([run_as_user.clone()]),
                )
                .await?,
            )
            .await?;
            let username = part_1;
            let group_name = part_2;
            let home_dir = part_3;
            uid = part_4;
            if !world.is_true(&group_name).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:unknown_group",
                            Args::new([username.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await);
            }
            hermes_home = call(
                world,
                "hermes_cli.gateway:_hermes_home_for_target_user",
                Args::new([home_dir.clone()]),
            )
            .await?;
            let target_root = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.gateway:Path",
                    Args::new([home_dir.clone()]),
                )
                .await?,
                &text(".hermes"),
            )
            .await?;
            let mut done_5 = block(async {
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:Path",
                                    Args::new([hermes_home.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        "relative_to",
                        Args::new([world.call(&target_root, "resolve", Args::default()).await?]),
                    )
                    .await?;
                profile_arg = call(
                    world,
                    "hermes_cli.gateway:_profile_arg",
                    Args::new([hermes_home.clone()]).with("default_root", target_root.clone()),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                    done_5 = block(async {
                        profile_arg = call(
                            world,
                            "hermes_cli.gateway:_profile_arg",
                            Args::new([hermes_home.clone()]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            python_path = call(
                world,
                "hermes_cli.gateway:_remap_path_for_user",
                Args::new([python_path.clone(), home_dir.clone()]),
            )
            .await?;
            working_dir = if world.is_true(&hermes_home).await? {
                call(world, "builtins:str", Args::new([hermes_home.clone()])).await?
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_remap_path_for_user",
                    Args::new([working_dir.clone(), home_dir.clone()]),
                )
                .await?
            };
            project_root = call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:_remap_path_for_user",
                    Args::new([
                        call(world, "builtins:str", Args::new([project_root.clone()])).await?,
                        home_dir.clone(),
                    ]),
                )
                .await?]),
            )
            .await?;
            path_entries = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &path_entries).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let p = thing_9;
                    all_7.push(
                        call(
                            world,
                            "hermes_cli.gateway:_remap_path_for_user",
                            Args::new([p.clone(), home_dir.clone()]),
                        )
                        .await?,
                    );
                }
                all_7
            });
            let target_node_entries = list(vec![]);
            call(
                world,
                "hermes_cli.gateway:_append_node_dir_for_service",
                Args::new([
                    target_node_entries.clone(),
                    if world.is_true(&hermes_home).await? {
                        call(
                            world,
                            "hermes_cli.gateway:Path",
                            Args::new([hermes_home.clone()]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                ]),
            )
            .await?;
            path_entries = op(
                world,
                Op::Add,
                &list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &target_node_entries).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let e = thing_12;
                        if !(!contains(world, &path_entries, &e).await?) {
                            continue;
                        }
                        all_10.push(e.clone());
                    }
                    all_10
                }),
                &path_entries,
            )
            .await?;
            user_home = call(
                world,
                "hermes_cli.gateway:Path",
                Args::new([home_dir.clone()]),
            )
            .await?;
            identity = call(
                world,
                "hermes_cli.gateway:SystemIdentity",
                Args::new([
                    username.clone(),
                    group_name.clone(),
                    home_dir.clone(),
                    uid.clone(),
                ]),
            )
            .await?;
            extra_env = call(
                world,
                "hermes_cli.gateway:_ld_library_path_line",
                Args::default()
                    .with("system", Val::Bool(true))
                    .with("target_home_dir", home_dir.clone()),
            )
            .await?;
        } else {
            hermes_home = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            profile_arg = call(
                world,
                "hermes_cli.gateway:_profile_arg",
                Args::new([hermes_home.clone()]),
            )
            .await?;
            user_home = world
                .call(
                    &world.look_up("hermes_cli.gateway:Path").await?,
                    "home",
                    Args::default(),
                )
                .await?;
            identity = Val::None;
            extra_env = call(
                world,
                "hermes_cli.gateway:_ld_library_path_line",
                Args::default().with("system", Val::Bool(false)),
            )
            .await?;
        }
        let watchdog_seconds = call(
            world,
            "hermes_cli.gateway:_systemd_watchdog_seconds",
            Args::new([
                hermes_home.clone(),
                if world.is_true(&system).await? {
                    uid.clone()
                } else {
                    Val::None
                },
            ]),
        )
        .await?;
        world
            .call(
                &path_entries,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:_build_user_local_paths",
                    Args::new([user_home.clone(), path_entries.clone()]),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &path_entries,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:_build_wsl_interop_paths",
                    Args::new([path_entries.clone()]),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &path_entries,
                "extend",
                Args::new([list(vec![
                    text("/usr/local/sbin"),
                    text("/usr/local/bin"),
                    text("/usr/sbin"),
                    text("/usr/bin"),
                    text("/sbin"),
                    text("/bin"),
                ])]),
            )
            .await?;
        let sane_path = world
            .call(&text(":"), "join", Args::new([path_entries.clone()]))
            .await?;
        let start = world
            .call(
                &installation_command,
                "__call__",
                Args::new([
                    project_root.clone(),
                    list({
                        let mut all_13 = Vec::new();
                        all_13.extend(
                            world
                                .items(
                                    &call(world, "shlex:split", Args::new([profile_arg.clone()]))
                                        .await?,
                                )
                                .await?,
                        );
                        all_13.push(text("gateway"));
                        all_13.push(text("run"));
                        all_13
                    }),
                ])
                .with("python", python_path.clone())
                .with("home", hermes_home.clone()),
            )
            .await?;
        let cleanup = world
            .call(
                &installation_command,
                "__call__",
                Args::new([project_root.clone()])
                    .with("module", text("gateway.cgroup_cleanup"))
                    .with("python", python_path.clone())
                    .with("home", hermes_home.clone()),
            )
            .await?;
        let stop_mark = world
            .call(
                &installation_command,
                "__call__",
                Args::new([project_root.clone()])
                    .with("module", text("gateway.systemd_stop_mark"))
                    .with("python", python_path.clone())
                    .with("home", hermes_home.clone()),
            )
            .await?;
        let systemd_bundled_env_block = world
            .look_up("hermes_cli.gateway_bundled_env:systemd_bundled_env_block")
            .await?;
        let bundled_env_block = world
            .call(
                &systemd_bundled_env_block,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:get_systemd_unit_path",
                    Args::default().with("system", system.clone()),
                )
                .await?]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:render_systemd_unit",
            Args::new([call(
                world,
                "hermes_cli.gateway:UnitText",
                Args::new([
                    world
                        .look_up("hermes_cli.gateway:SERVICE_DESCRIPTION")
                        .await?,
                    identity.clone(),
                    watchdog_seconds.clone(),
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_command",
                        Args::new([start.clone()]),
                    )
                    .await?,
                    working_dir.clone(),
                    extra_env.clone(),
                    sane_path.clone(),
                    hermes_home.clone(),
                    bundled_env_block.clone(),
                    world
                        .look_up("hermes_cli.gateway:GATEWAY_SERVICE_RESTART_EXIT_CODE")
                        .await?,
                    world
                        .look_up("hermes_cli.gateway:GATEWAY_FATAL_CONFIG_EXIT_CODE")
                        .await?,
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_command",
                        Args::new([stop_mark.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_command",
                        Args::new([cleanup.clone()]),
                    )
                    .await?,
                    restart_timeout.clone(),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_normalize_service_definition`
fn normalize_service_definition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world.call(&text_, "strip", Args::default()).await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let line = thing_3;
                        all_1.push(world.call(&line, "rstrip", Args::default()).await?);
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `hermes_cli.gateway:_strip_optional_systemd_directives`
fn strip_optional_systemd_directives(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let filtered = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let stripped = world.call(&line, "strip", Args::default()).await?;
            let is_directive = {
                let first_3 = stripped.clone();
                if world.is_true(&first_3).await? {
                    Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(&stripped, "startswith", Args::new([text("#")]))
                                    .await?,
                            )
                            .await?),
                    )
                } else {
                    first_3
                }
            };
            if !(world.is_true(&is_directive).await?
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.gateway:_SYSTEMD_OPTIONAL_DIRECTIVES")
                        .await?,
                    &world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&stripped, "split", Args::new([text("="), Val::Int(1)]))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?))
            {
                world
                    .call(&filtered, "append", Args::new([line.clone()]))
                    .await?;
            }
        }
        world
            .call(&text("\n"), "join", Args::new([filtered.clone()]))
            .await
    })
}

/// `hermes_cli.gateway:_normalize_launchd_plist_for_comparison`
fn normalize_launchd_plist_for_comparison(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let normalize_plist_path_for_comparison = world
            .look_up("hermes_cli.gateway_launchd:normalize_plist_path_for_comparison")
            .await?;
        world
            .call(
                &normalize_plist_path_for_comparison,
                "__call__",
                Args::new([text_.clone()]),
            )
            .await
    })
}

/// `hermes_cli.gateway:systemd_unit_is_current`
fn systemd_unit_is_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        call(
            world,
            "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let account = if world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:resolved_unit_account",
                Args::new([unit_path.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !(world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?)
            || (world.is_true(&system).await? && account.is_none())
        {
            return Ok(Val::Bool(false));
        }
        let installed = world
            .call(
                &unit_path,
                "read_text",
                Args::default().with("encoding", text("utf-8-sig")),
            )
            .await?;
        let expected = call(
            world,
            "hermes_cli.gateway:generate_systemd_unit",
            Args::default().with("system", system.clone()).with(
                "run_as_user",
                if world.is_true(&account).await? {
                    item(world, &account, &Val::Int(0)).await?
                } else {
                    Val::None
                },
            ),
        )
        .await?;
        let norm = world.closure(
            "hermes_cli.gateway:systemd_unit_is_current.<locals>.<lambda>",
            &[],
            systemd_unit_is_current_lambda,
            vec![Param {
                name: "text",
                kind: "",
                default: None,
            }],
            &[],
        );
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&norm, "__call__", Args::new([installed.clone()]))
                    .await?,
                &world
                    .call(&norm, "__call__", Args::new([expected.clone()]))
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:systemd_unit_is_current.<locals>.<lambda>`
fn systemd_unit_is_current_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        Ok(call(
            world,
            "hermes_cli.gateway:_normalize_service_definition",
            Args::new([call(
                world,
                "hermes_cli.gateway:_strip_optional_systemd_directives",
                Args::new([text_.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `hermes_cli.gateway:_retire_hermes_replace_dropin`
fn retire_hermes_replace_dropin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let dropin = op(
            world,
            Op::Div,
            &op(world, Op::Div, &world.get(&unit_path, "parent").await?, &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &world.get(&unit_path, "name").await?, ' ', "").await?;
                shown_1.push_str(".d");
                Val::from(shown_1)
            })
            .await?,
            &text("20-replace.conf"),
        )
        .await?;
        let mut text_ = Val::None;
        let mut done_2 = block(async {
            text_ = world
                .call(
                    &dropin,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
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
        if !({
            let mut found_4 = true;
            let mut each_6 = Each::of(
                world,
                &Val::tuple([
                    text("Added to end the gateway respawn storm"),
                    text("--replace"),
                    text("ExecStart="),
                ]),
            )
            .await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let token = thing_7;
                if !(contains(world, &text_, &token).await?) {
                    found_4 = false;
                    break 'search_5;
                }
            }
            found_4
        }) {
            return Ok(Val::Bool(false));
        }
        world.call(&dropin, "unlink", Args::default()).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:refresh_systemd_unit_if_needed`
fn refresh_systemd_unit_if_needed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if !(world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_owner")
                            .await?,
                        "unit_belongs_to_caller",
                        Args::new([unit_path.clone(), system.clone(), text("rewrite")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let current = call(
            world,
            "hermes_cli.gateway:systemd_unit_is_current",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_retire_hermes_replace_dropin",
                    Args::default().with("system", system.clone()),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("daemon-reload")])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(true))
                    .with("timeout", Val::Int(30)),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1
                        .push_str("↻ Removed the stale Hermes --replace drop-in from the gateway ");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_service_scope_label",
                            Args::new([system.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" service");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            if world.is_true(&current).await? {
                return Ok(Val::Bool(true));
            }
        } else if world.is_true(&current).await? {
            return Ok(Val::Bool(false));
        }
        let expected_user = if world.is_true(&system).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_writes")
                        .await?,
                    "account_to_regenerate",
                    Args::new([unit_path.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if world.is_true(&system).await? && expected_user.is_none() {
            return Ok(Val::Bool(false));
        }
        let new_unit = call(
            world,
            "hermes_cli.gateway:generate_systemd_unit",
            Args::default()
                .with("system", system.clone())
                .with("run_as_user", expected_user.clone()),
        )
        .await?;
        if !world.is_true(&system).await? && {
            let mut found_2 = false;
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    text("/pytest-of-"),
                    text("/hermes_test\""),
                    text("/hermes_test/"),
                ]),
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let m = thing_5;
                if (contains(world, &new_unit, &m).await?) {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        } {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_owner")
                            .await?,
                        "refuse_service_write",
                        Args::new([new_unit.clone(), text("systemd unit")])
                            .with("system", system.clone())
                            .with("run_as_user", expected_user.clone()),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway:_prepare_service_launcher",
            Args::default()
                .with("system", system.clone())
                .with("run_as_user", expected_user.clone()),
        )
        .await?;
        world
            .call(
                &unit_path,
                "write_text",
                Args::new([new_unit.clone()]).with("encoding", text("utf-8")),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![text("daemon-reload")])])
                .with("system", system.clone())
                .with("check", Val::Bool(true))
                .with("timeout", Val::Int(30)),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("↻ Updated gateway ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:_service_scope_label",
                        Args::new([system.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" service definition to match the current Hermes install");
                Val::from(shown_6)
            }]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_print_linger_enable_warning`
fn print_linger_enable_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let username = locals.take("username");
        let detail = locals.take("detail");
        let system = locals.take("system");
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&system).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("⚠ Linger not enabled for ");
                    shown_1 += &shown(world, &username, ' ', "").await?;
                    shown_1.push_str(" — cron and Kanban workers cannot start (no user D-Bus).");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "⚠ Linger not enabled — gateway may stop when you close this terminal.",
                )]),
            )
            .await?;
        }
        if world.is_true(&detail).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("  Auto-enable failed: ");
                    shown_2 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([if world.is_true(&system).await? {
                text("  Enable it manually:")
            } else {
                text("  On headless servers (VPS, cloud instances) run:")
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("    sudo loginctl enable-linger ");
                shown_3 += &shown(world, &username, ' ', "").await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([text("  Then restart the gateway:")]),
        )
        .await?;
        let [part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_4;
        let _unused = part_5;
        let user_flag = part_6;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("    ");
                shown_7 += &shown(world, &sudo, ' ', "").await?;
                shown_7.push_str("systemctl ");
                shown_7 += &shown(world, &user_flag, ' ', "").await?;
                shown_7.push_str("restart ");
                shown_7 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(".service");
                Val::from(shown_7)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_ensure_linger_enabled`
fn ensure_linger_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut username = locals.take("username");
        let system = locals.take("system");
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_termux", Args::default()).await?)
            .await?
            || !(world
                .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if username.is_none() {
            let getpass = world.look_up("getpass").await?;
            username = world.call(&getpass, "getuser", Args::default()).await?;
        }
        let enabled_msg = if world.is_true(&system).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("✓ Systemd linger is enabled for ");
                shown_1 += &shown(world, &username, ' ', "").await?;
                shown_1.push_str(" (worker D-Bus available)");
                Val::from(shown_1)
            }
        } else {
            text("✓ Systemd linger is enabled (service survives logout)")
        };
        if !(world
            .is_true(&world.call(&username, "isdigit", Args::default()).await?)
            .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:Path",
                                Args::new([{
                                    let mut shown_2 = String::new();
                                    shown_2.push_str("/var/lib/systemd/linger/");
                                    shown_2 += &shown(world, &username, ' ', "").await?;
                                    Val::from(shown_2)
                                }]),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            call(world, "builtins:print", Args::new([enabled_msg.clone()])).await?;
            return Ok(Val::Bool(false));
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:get_systemd_linger_status",
                Args::new([username.clone()]),
            )
            .await?,
        )
        .await?;
        let linger_enabled = part_3;
        let linger_detail = part_4;
        if matches!(linger_enabled.clone(), Val::Bool(true)) {
            call(world, "builtins:print", Args::new([enabled_msg.clone()])).await?;
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&call(world, "shutil:which", Args::new([text("loginctl")])).await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.gateway:_print_linger_enable_warning",
                Args::new([username.clone(), {
                    let first_5 = linger_detail.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text("loginctl not found")
                    }
                }])
                .with("system", system.clone()),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        if world.is_true(&system).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("Enabling linger for ");
                    shown_6 += &shown(world, &username, ' ', "").await?;
                    shown_6.push_str(" so cron and Kanban workers can reach systemd-run --user...");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Enabling linger so the gateway survives SSH logout...",
                )]),
            )
            .await?;
        }
        let mut result = Val::None;
        let mut done_7 = block(async {
            result = call(
                world,
                "hermes_cli.gateway:_loginctl_enable_linger",
                Args::new([username.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_8.clone());
                done_7 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway:_print_linger_enable_warning",
                        Args::new([
                            username.clone(),
                            call(world, "builtins:str", Args::new([e.clone()])).await?,
                        ])
                        .with("system", system.clone()),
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
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            call(
                world,
                "hermes_cli.gateway:_print_linger_enable_warning",
                Args::new([username.clone(), {
                    let first_9 = call(
                        world,
                        "hermes_cli.gateway:_completed_process_detail",
                        Args::new([result.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        linger_detail.clone()
                    }
                }])
                .with("system", system.clone()),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:print",
            Args::new([if world.is_true(&system).await? {
                {
                    let mut shown_10 = String::new();
                    shown_10.push_str("✓ Enabled linger for ");
                    shown_10 += &shown(world, &username, ' ', "").await?;
                    Val::from(shown_10)
                }
            } else {
                text("✓ Linger enabled — gateway will persist after logout")
            }]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_ensure_system_service_linger`
fn ensure_system_service_linger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let username = locals.take("username");
        let mut ids = Val::None;
        if ({
            ids = call(
                world,
                "hermes_cli.gateway:account_ids",
                Args::new([username.clone()]),
            )
            .await?;
            ids.clone()
        }
        .is_none())
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_ensure_linger_enabled",
                        Args::new([username.clone()]).with("system", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(if ids.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("⚠ Linger not checked: ");
                        shown_1 += &shown(world, &username, ' ', "").await?;
                        shown_1.push_str(" has no account on this host.");
                        Val::from(shown_1)
                    }]),
                )
                .await?
            } else {
                Val::None
            });
        }
        let uid = item(world, &ids, &Val::Int(1)).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_wait_for_target_user_bus",
                    Args::new([uid.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("✓ /run/user/");
                    shown_2 += &shown(world, &uid, ' ', "").await?;
                    shown_2.push_str(
                        "/bus is up — cron and Kanban workers can use systemd-run --user",
                    );
                    Val::from(shown_2)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("⚠ /run/user/");
                    shown_3 += &shown(world, &uid, ' ', "").await?;
                    shown_3.push_str("/bus did not appear within 5s.");
                    Val::from(shown_3)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("  Start the user manager: sudo systemctl start user@");
                    shown_4 += &shown(world, &uid, ' ', "").await?;
                    shown_4.push_str(".service");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_systemd_unit_is_active",
                    Args::default().with("system", Val::Bool(true)),
                )
                .await?,
            )
            .await?
        {
            call(world, "builtins:print", Args::new([text("  The running gateway was started without a user D-Bus; restart it to pick one up:")])).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("    sudo systemctl restart ");
                    shown_5 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:get_service_name",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str(".service");
                    Val::from(shown_5)
                }]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_select_systemd_scope`
fn select_systemd_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        Ok({
            let first_2 = system.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:get_systemd_unit_path",
                                Args::default().with("system", Val::Bool(true)),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !(world
                                .is_true(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "hermes_cli.gateway:get_systemd_unit_path",
                                                Args::default().with("system", Val::Bool(false)),
                                            )
                                            .await?,
                                            "exists",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?),
                        )
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `hermes_cli.gateway:_system_scope_wizard_would_need_root`
fn system_scope_wizard_would_need_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if equal(
            world,
            &call(world, "os:geteuid", Args::default()).await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway:_select_systemd_scope",
            Args::default().with("system", system.clone()),
        )
        .await
    })
}

/// `hermes_cli.gateway:_print_system_scope_remediation`
fn print_system_scope_remediation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        call(
            world,
            "hermes_cli.gateway:print_warning",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Gateway is installed as a system-wide service — ");
                shown_1 += &shown(world, &action, ' ', "").await?;
                shown_1.push_str(" requires root.");
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("  Options:")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("    1. ");
                shown_2 += &shown(
                    world,
                    &world.call(&action, "capitalize", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" it this time:");
                Val::from(shown_2)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("         sudo systemctl ");
                shown_3 += &shown(world, &action, ' ', "").await?;
                shown_3.push_str(" ");
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "    2. Switch to a per-user service (recommended for personal use):",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("         sudo hermes gateway uninstall --system")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("         hermes gateway install")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text("         hermes gateway start")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_get_restart_drain_timeout`
fn get_restart_drain_timeout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = world
            .call(
                &call(
                    world,
                    "os:getenv",
                    Args::new([text("HERMES_RESTART_DRAIN_TIMEOUT"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            let cfg = world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_writes")
                        .await?,
                    "timeout_config",
                    Args::new([world.look_up("hermes_cli.gateway:read_raw_config").await?]),
                )
                .await?;
            let agent_cfg = if world
                .is_instance(&cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &cfg,
                        "get",
                        Args::new([text("agent"), NewDict::default().done()]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            raw = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &agent_cfg,
                        "get",
                        Args::new([
                            text("restart_drain_timeout"),
                            world
                                .look_up("hermes_cli.gateway:DEFAULT_GATEWAY_RESTART_DRAIN_TIMEOUT")
                                .await?,
                        ]),
                    )
                    .await?]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:parse_restart_drain_timeout",
            Args::new([raw.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_agent_timeout_setting`
fn agent_timeout_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let key = locals.take("key");
        let parse = locals.take("parse");
        let env_raw = call(world, "os:getenv", Args::new([env_var.clone()])).await?;
        if !env_raw.is_none()
            && (!equal(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([env_raw.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &text(""),
            )
            .await?)
        {
            return world
                .call(&parse, "__call__", Args::new([env_raw.clone()]))
                .await;
        }
        let cfg = world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_writes")
                    .await?,
                "timeout_config",
                Args::new([world.look_up("hermes_cli.gateway:read_raw_config").await?]),
            )
            .await?;
        let agent_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("agent"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        if world
            .is_instance(&agent_cfg, &world.name("builtins:dict")?)
            .await?
            && (contains(world, &agent_cfg, &key).await?)
        {
            return world
                .call(
                    &parse,
                    "__call__",
                    Args::new([world
                        .call(&agent_cfg, "get", Args::new([key.clone()]))
                        .await?]),
                )
                .await;
        }
        world.call(&parse, "__call__", Args::new([Val::None])).await
    })
}

/// `hermes_cli.gateway:_get_cron_drain_timeout`
fn get_cron_drain_timeout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:_agent_timeout_setting",
            Args::new([
                text("HERMES_CRON_DRAIN_TIMEOUT"),
                text("cron_drain_timeout"),
                world
                    .look_up("hermes_cli.gateway:parse_cron_drain_timeout")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_get_restart_exit_wait_budget`
fn get_restart_exit_wait_budget(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:resolve_restart_exit_wait_budget",
            Args::new([
                call(
                    world,
                    "hermes_cli.gateway:_get_restart_drain_timeout",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway:_agent_timeout_setting",
                    Args::new([
                        text("HERMES_RESTART_AFTER_TURN_TIMEOUT"),
                        text("restart_after_turn_timeout"),
                        world
                            .look_up("hermes_cli.gateway:parse_restart_after_turn_timeout")
                            .await?,
                    ]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway:_get_cron_drain_timeout",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway:systemd_install`
fn systemd_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let system = locals.take("system");
        let run_as_user = locals.take("run_as_user");
        let enable_on_startup = locals.take("enable_on_startup");
        let non_interactive = locals.take("non_interactive");
        let force_unit_path = locals.take("force_unit_path");
        if world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:_require_root_for_system_service",
                Args::new([text("install")]),
            )
            .await?;
        }
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let unit_belongs_to_caller = world
            .look_up("hermes_cli.gateway_service_owner:unit_belongs_to_caller")
            .await?;
        if !world.is_true(&force_unit_path).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &unit_belongs_to_caller,
                            "__call__",
                            Args::new([
                                unit_path.clone(),
                                system.clone(),
                                text("overwrite"),
                                run_as_user.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?)
        {
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:has_legacy_hermes_units",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "hermes_cli.gateway:print_legacy_unit_warning",
                Args::default(),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            if world.is_true(&non_interactive).await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway:prompt_yes_no",
                            Args::new([
                                text("Remove the legacy unit(s) before installing?"),
                                Val::Bool(true),
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                let [part_1, part_2] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:remove_legacy_hermes_units",
                        Args::default().with("interactive", Val::Bool(false)),
                    )
                    .await?,
                )
                .await?;
                let _unused = part_1;
                let remaining = part_2;
                call(world, "builtins:print", Args::default()).await?;
                if world.is_true(&remaining).await? {
                    let is_root = Val::Bool(
                        equal(
                            world,
                            &call(world, "os:geteuid", Args::default()).await?,
                            &Val::Int(0),
                        )
                        .await?,
                    );
                    let unremovable_sys = if world.is_true(&is_root).await? {
                        call(world, "builtins:set", Args::default()).await?
                    } else {
                        set(world, {
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.gateway:_find_legacy_hermes_units",
                                    Args::default(),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                                let _unused = part_6;
                                let p = part_7;
                                let s = part_8;
                                if !world.is_true(&s).await? {
                                    continue;
                                }
                                all_3.push(p.clone());
                            }
                            all_3
                        })
                        .await?
                    };
                    if {
                        let mut found_9 = false;
                        let mut each_11 = Each::of(world, &remaining).await?;
                        'search_10: while let Some(thing_12) = each_11.next(world).await? {
                            let p = thing_12;
                            if (!contains(world, &unremovable_sys, &p).await?) {
                                found_9 = true;
                                break 'search_10;
                            }
                        }
                        found_9
                    } {
                        call(world, "hermes_cli.gateway:print_error", Args::new([text("Could not remove legacy unit(s); aborting install to avoid running two gateways.")])).await?;
                        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
                    }
                }
            }
        }
        let scope_label = call(
            world,
            "hermes_cli.gateway:_service_scope_label",
            Args::new([system.clone()]),
        )
        .await?;
        let [part_13, part_14, part_15] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_13;
        let scope_flag = part_14;
        let user_flag = part_15;
        if world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?
            && !world.is_true(&force_unit_path).await?
        {
            call(
                world,
                "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
                Args::default().with("system", system.clone()),
            )
            .await?;
        }
        let mut configured_user = Val::None;
        if world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?
            && !(world.is_true(&force).await? || world.is_true(&force_unit_path).await?)
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_writes")
                        .await?,
                    "require_known_unit_account",
                    Args::new([unit_path.clone(), system.clone()]),
                )
                .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:systemd_unit_is_current",
                        Args::default().with("system", system.clone()),
                    )
                    .await?,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("↻ Repairing outdated ");
                        shown_16 += &shown(world, &scope_label, ' ', "").await?;
                        shown_16.push_str(" systemd service at: ");
                        shown_16 += &shown(world, &unit_path, ' ', "").await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway:refresh_systemd_unit_if_needed",
                    Args::default().with("system", system.clone()),
                )
                .await?;
                if world.is_true(&enable_on_startup).await? {
                    call(
                        world,
                        "hermes_cli.gateway:_run_systemctl",
                        Args::new([list(vec![
                            text("enable"),
                            call(
                                world,
                                "hermes_cli.gateway:get_service_name",
                                Args::default(),
                            )
                            .await?,
                        ])])
                        .with("system", system.clone())
                        .with("check", Val::Bool(true))
                        .with("timeout", Val::Int(30)),
                    )
                    .await?;
                }
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_17 = String::new();
                        shown_17.push_str("✓ ");
                        shown_17 += &shown(
                            world,
                            &world
                                .call(&scope_label, "capitalize", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_17.push_str(" service definition updated");
                        Val::from(shown_17)
                    }]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_18 = String::new();
                        shown_18.push_str("Service already installed at: ");
                        shown_18 += &shown(world, &unit_path, ' ', "").await?;
                        Val::from(shown_18)
                    }]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("Use --force to reinstall")]),
                )
                .await?;
                if world.is_true(&enable_on_startup).await? {
                    let enabled = call(
                        world,
                        "hermes_cli.gateway:_run_systemctl",
                        Args::new([list(vec![
                            text("enable"),
                            call(
                                world,
                                "hermes_cli.gateway:get_service_name",
                                Args::default(),
                            )
                            .await?,
                        ])])
                        .with("system", system.clone())
                        .with("check", Val::Bool(false))
                        .with("timeout", Val::Int(30)),
                    )
                    .await?;
                    if !equal(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([enabled.clone(), text("returncode"), Val::Int(0)]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        call(
                            world,
                            "hermes_cli.gateway:print_warning",
                            Args::new([{
                                let mut shown_19 = String::new();
                                shown_19.push_str("could not enable ");
                                shown_19 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.gateway:get_service_name",
                                        Args::default(),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_19.push_str(" at boot (systemctl enable exited ");
                                shown_19 += &shown(
                                    world,
                                    &world.get(&enabled, "returncode").await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_19.push_str("); a reboot may come up with no gateway");
                                Val::from(shown_19)
                            }]),
                        )
                        .await?;
                    }
                }
            }
            configured_user = if world.is_true(&system).await? {
                call(
                    world,
                    "hermes_cli.gateway:_read_systemd_user_from_unit",
                    Args::new([unit_path.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&configured_user).await? {
                call(
                    world,
                    "hermes_cli.gateway:_ensure_system_service_linger",
                    Args::new([configured_user.clone()]),
                )
                .await?;
            } else if !world.is_true(&system).await? {
                call(
                    world,
                    "hermes_cli.gateway:_ensure_linger_enabled",
                    Args::default(),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&unit_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if world.is_true(&system).await?
            && (equal(
                world,
                &world
                    .call(
                        &{
                            let first_20 = run_as_user.clone();
                            if world.is_true(&first_20).await? {
                                first_20
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &text("root"),
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.gateway:print_warning",
                Args::new([text("Installing gateway service to run as root.")]),
            )
            .await?;
            call(world, "hermes_cli.gateway:print_info", Args::new([text("  This is fine for LXC/container environments but not recommended on bare-metal hosts.")])).await?;
        }
        let new_unit = call(
            world,
            "hermes_cli.gateway:generate_systemd_unit",
            Args::default()
                .with("system", system.clone())
                .with("run_as_user", run_as_user.clone()),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_owner")
                            .await?,
                        "refuse_service_write",
                        Args::new([new_unit.clone(), text("systemd unit")])
                            .with("system", system.clone())
                            .with("run_as_user", run_as_user.clone()),
                    )
                    .await?,
            )
            .await?
        {
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_21 = String::new();
                shown_21.push_str("Installing ");
                shown_21 += &shown(world, &scope_label, ' ', "").await?;
                shown_21.push_str(" systemd service to: ");
                shown_21 += &shown(world, &unit_path, ' ', "").await?;
                Val::from(shown_21)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_prepare_service_launcher",
            Args::default()
                .with("system", system.clone())
                .with("run_as_user", run_as_user.clone()),
        )
        .await?;
        world
            .call(
                &unit_path,
                "write_text",
                Args::new([new_unit.clone()]).with("encoding", text("utf-8")),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![text("daemon-reload")])])
                .with("system", system.clone())
                .with("check", Val::Bool(true))
                .with("timeout", Val::Int(30)),
        )
        .await?;
        if world.is_true(&enable_on_startup).await? {
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![
                    text("enable"),
                    call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                ])])
                .with("system", system.clone())
                .with("check", Val::Bool(true))
                .with("timeout", Val::Int(30)),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_22 = String::new();
                shown_22.push_str("✓ ");
                shown_22 += &shown(
                    world,
                    &world
                        .call(&scope_label, "capitalize", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_22.push_str(" service ");
                shown_22 += &shown(
                    world,
                    &if world.is_true(&enable_on_startup).await? {
                        text("installed and enabled")
                    } else {
                        text("installed")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_22.push_str("!");
                Val::from(shown_22)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(world, "builtins:print", Args::new([text("Next steps:")])).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_23 = String::new();
                shown_23.push_str("  ");
                shown_23 += &shown(world, &sudo, ' ', "").await?;
                shown_23.push_str("hermes gateway start");
                shown_23 += &shown(world, &scope_flag, ' ', "").await?;
                shown_23.push_str("              # Start the service");
                Val::from(shown_23)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_24 = String::new();
                shown_24.push_str("  ");
                shown_24 += &shown(world, &sudo, ' ', "").await?;
                shown_24.push_str("hermes gateway status");
                shown_24 += &shown(world, &scope_flag, ' ', "").await?;
                shown_24.push_str("             # Check status");
                Val::from(shown_24)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_25 = String::new();
                shown_25.push_str("  journalctl ");
                shown_25 += &shown(world, &user_flag, ' ', "").await?;
                shown_25.push_str("-u ");
                shown_25 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_25.push_str(" -f  # View logs");
                Val::from(shown_25)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&system).await? {
            configured_user = call(
                world,
                "hermes_cli.gateway:_read_systemd_user_from_unit",
                Args::new([unit_path.clone()]),
            )
            .await?;
            if world.is_true(&configured_user).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_26 = String::new();
                        shown_26.push_str("Configured to run as: ");
                        shown_26 += &shown(world, &configured_user, ' ', "").await?;
                        Val::from(shown_26)
                    }]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway:_ensure_system_service_linger",
                    Args::new([configured_user.clone()]),
                )
                .await?;
            }
        } else {
            call(
                world,
                "hermes_cli.gateway:_ensure_linger_enabled",
                Args::default(),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:print_systemd_scope_conflict_warning",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:print_legacy_unit_warning",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_systemd_scope_preamble`
fn systemd_scope_preamble(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let mut system = locals.take("system");
        let require_installed = locals.take("require_installed");
        let preflight_user = locals.take("preflight_user");
        system = call(
            world,
            "hermes_cli.gateway:_select_systemd_scope",
            Args::new([system.clone()]),
        )
        .await?;
        if world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:_require_root_for_system_service",
                Args::new([action.clone()]),
            )
            .await?;
        } else if world.is_true(&preflight_user).await? {
            call(
                world,
                "hermes_cli.gateway:_preflight_user_systemd",
                Args::default(),
            )
            .await?;
        }
        if world.is_true(&require_installed).await? {
            call(
                world,
                "hermes_cli.gateway:_require_service_installed",
                Args::new([action.clone()]).with("system", system.clone()),
            )
            .await?;
        }
        Ok(system.clone())
    })
}

/// `hermes_cli.gateway:_systemd_unit_belongs_to_current_home`
fn systemd_unit_belongs_to_current_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let foreign = world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_owner")
                    .await?,
                "foreign_systemd_unit_home",
                Args::new([system.clone()]),
            )
            .await?;
        if !foreign.is_none() {
            call(
                world,
                "hermes_cli.gateway:print_warning",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Refusing to remove ");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:get_systemd_unit_path",
                            Args::default().with("system", system.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(": it runs HERMES_HOME=");
                    shown_1 += &shown(world, &foreign, ' ', "").await?;
                    shown_1.push_str(", but this process has HERMES_HOME=");
                    shown_1 += &shown(
                        world,
                        &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let unit_home = call(
            world,
            "hermes_cli.gateway:_hermes_home_from_systemd_unit_file",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if unit_home.is_none()
            || (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:Path",
                                    Args::new([unit_home.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.gateway:print_warning",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("Refusing to remove ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:get_systemd_unit_path",
                        Args::default().with("system", system.clone()),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(": it runs HERMES_HOME=");
                shown_2 += &shown(world, &unit_home, ' ', "").await?;
                shown_2.push_str(", but this process has HERMES_HOME=");
                shown_2 += &shown(
                    world,
                    &call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            }]),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway:systemd_uninstall`
fn systemd_uninstall(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut system = locals.take("system");
        system = call(
            world,
            "hermes_cli.gateway:_systemd_scope_preamble",
            Args::new([text("uninstall"), system.clone()])
                .with("require_installed", Val::Bool(false)),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_systemd_unit_belongs_to_current_home",
                    Args::new([system.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![
                text("stop"),
                call(
                    world,
                    "hermes_cli.gateway:get_service_name",
                    Args::default(),
                )
                .await?,
            ])])
            .with("system", system.clone())
            .with("check", Val::Bool(false))
            .with("timeout", Val::Int(90)),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![
                text("disable"),
                call(
                    world,
                    "hermes_cli.gateway:get_service_name",
                    Args::default(),
                )
                .await?,
            ])])
            .with("system", system.clone())
            .with("check", Val::Bool(false))
            .with("timeout", Val::Int(30)),
        )
        .await?;
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?
        {
            world.call(&unit_path, "unlink", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("✓ Removed ");
                    shown_1 += &shown(world, &unit_path, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![text("daemon-reload")])])
                .with("system", system.clone())
                .with("check", Val::Bool(true))
                .with("timeout", Val::Int(30)),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("✓ ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:_service_scope_label",
                                Args::new([system.clone()]),
                            )
                            .await?,
                            "capitalize",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" service uninstalled");
                Val::from(shown_2)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_service_not_installed`
fn print_service_not_installed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_1;
        let scope_flag = part_2;
        let _unused = part_3;
        call(
            world,
            "builtins:print",
            Args::new([text("✗ Gateway service is not installed")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("  Run: ");
                shown_4 += &shown(world, &sudo, ' ', "").await?;
                shown_4.push_str("hermes gateway install");
                shown_4 += &shown(world, &scope_flag, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_require_service_installed`
fn require_service_installed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway:get_systemd_unit_path",
                            Args::default().with("system", system.clone()),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.gateway:_print_service_not_installed",
                Args::new([system.clone()]),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:systemd_start`
fn systemd_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut system = locals.take("system");
        system = call(
            world,
            "hermes_cli.gateway:_systemd_scope_preamble",
            Args::new([text("start"), system.clone()]).with("preflight_user", Val::Bool(true)),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_owner")
                    .await?,
                "refuse_foreign_systemd_unit",
                Args::new([text("start"), system.clone()]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:refresh_systemd_unit_if_needed",
            Args::default().with("system", system.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![
                text("start"),
                call(
                    world,
                    "hermes_cli.gateway:get_service_name",
                    Args::default(),
                )
                .await?,
            ])])
            .with("system", system.clone())
            .with("check", Val::Bool(true))
            .with("timeout", Val::Int(30)),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✓ ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:_service_scope_label",
                                Args::new([system.clone()]),
                            )
                            .await?,
                            "capitalize",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" service started");
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:systemd_stop`
fn systemd_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut system = locals.take("system");
        system = call(
            world,
            "hermes_cli.gateway:_systemd_scope_preamble",
            Args::new([text("stop"), system.clone()]),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_owner")
                    .await?,
                "refuse_foreign_systemd_unit",
                Args::new([text("stop"), system.clone()]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
            Args::default().with("system", system.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_mark_planned_stop",
            Args::default(),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![
                    text("stop"),
                    call(
                        world,
                        "hermes_cli.gateway:get_service_name",
                        Args::default(),
                    )
                    .await?,
                ])])
                .with("system", system.clone())
                .with("check", Val::Bool(true))
                .with("timeout", Val::Int(90)),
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
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_1 = block(async {
call(world, "builtins:print", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Gateway ");
shown_3 += &shown(world, &call(world, "hermes_cli.gateway:_service_scope_label", Args::new([system.clone()])).await?, ' ', "").await?;
shown_3.push_str(" service is still stopping after 90s; check `hermes gateway status` or logs for final shutdown state.");
Val::from(shown_3) }])).await?;
return Ok(Flow::Return(world.call(&world.look_up("hermes_cli.gateway:gateway_service_writes").await?, "refuse_unconfirmed_stop", Args::new([call(world, "hermes_cli.gateway:get_service_name", Args::default()).await?])).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("✓ ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:_service_scope_label",
                                Args::new([system.clone()]),
                            )
                            .await?,
                            "capitalize",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" service stopped");
                Val::from(shown_4)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:systemd_restart`
fn systemd_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut system = locals.take("system");
        system = call(
            world,
            "hermes_cli.gateway:_systemd_scope_preamble",
            Args::new([text("restart"), system.clone()]).with("preflight_user", Val::Bool(true)),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_owner")
                    .await?,
                "refuse_foreign_systemd_unit",
                Args::new([text("restart"), system.clone()]),
            )
            .await?;
        let caller_home = call(world, "os:environ.get", Args::new([text("HERMES_HOME")])).await?;
        call(
            world,
            "hermes_cli.gateway:refresh_systemd_unit_if_needed",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if world.is_true(&system).await?
            && (equal(
                world,
                &call(world, "os:environ.get", Args::new([text("HERMES_HOME")])).await?,
                &caller_home,
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
                Args::default().with("system", system.clone()),
            )
            .await?;
        }
        let pid = {
            let first_1 = world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_writes")
                        .await?,
                    "running_gateway_pid",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_systemd_main_pid",
                    Args::default().with("system", system.clone()),
                )
                .await?
            }
        };
        if !pid.is_none()
            && (equal(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:probe_gateway_loop_liveness",
                    Args::new([pid.clone()]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.gateway:GATEWAY_LOOP_WEDGED")
                    .await?,
            )
            .await?)
        {
            call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("⚠ Gateway PID ");
shown_2 += &shown(world, &pid, ' ', "").await?;
shown_2.push_str(" event loop is unresponsive — skipping graceful drain and forcing a bounded stop...");
Val::from(shown_2) }])).await?;
            call(
                world,
                "hermes_cli.gateway:_escalate_wedged_gateway",
                Args::new([pid.clone()]),
            )
            .await?;
            let svc = call(
                world,
                "hermes_cli.gateway:get_service_name",
                Args::default(),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("reset-failed"), svc.clone()])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(false))
                    .with("timeout", Val::Int(30)),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![text("restart"), svc.clone()])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(false))
                    .with("timeout", Val::Int(90)),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_wait_for_systemd_service_restart",
                Args::default()
                    .with("system", system.clone())
                    .with("previous_pid", pid.clone()),
            )
            .await?;
            return Ok(Val::None);
        }
        if !pid.is_none() {
            let service_action = call(
                world,
                "hermes_cli.gateway:_systemd_graceful_restart_action",
                Args::new([system.clone(), pid.clone()]),
            )
            .await?;
            if world.is_true(&service_action).await? {
                call(
                    world,
                    "hermes_cli.gateway:_systemd_reset_and_run",
                    Args::new([service_action.clone()])
                        .with("system", system.clone())
                        .with("previous_pid", pid.clone()),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_recover_pending_systemd_restart",
                    Args::default()
                        .with("system", system.clone())
                        .with("previous_pid", pid.clone()),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:_systemd_reset_and_run",
            Args::new([text("restart")])
                .with("system", system.clone())
                .with("previous_pid", pid.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_systemd_graceful_restart_action`
fn systemd_graceful_restart_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let pid = locals.take("pid");
        let scope_label = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway:_service_scope_label",
                    Args::new([system.clone()]),
                )
                .await?,
                "capitalize",
                Args::default(),
            )
            .await?;
        let wait_budget = call(
            world,
            "hermes_cli.gateway:_get_restart_exit_wait_budget",
            Args::default(),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("⏳ ");
                shown_1 += &shown(world, &scope_label, ' ', "").await?;
                shown_1.push_str(" service restarting gracefully (PID ");
                shown_1 += &shown(world, &pid, ' ', "").await?;
                shown_1.push_str(") — waiting up to ");
                shown_1 += &shown(world, &wait_budget, ' ', ".0f").await?;
                shown_1.push_str("s for in-flight turns + drain...");
                Val::from(shown_1)
            }]),
        )
        .await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let drain_progress_reporter = world
            .look_up("hermes_cli.update_cmd_drain_report:drain_progress_reporter")
            .await?;
        let leave_restart_pending = world
            .look_up("hermes_cli.update_cmd_drain_report:leave_restart_pending")
            .await?;
        let born = world
            .call(
                &get_process_start_time,
                "__call__",
                Args::new([pid.clone()]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_graceful_restart_via_sigusr1",
                    Args::new([pid.clone(), wait_budget.clone()]).with(
                        "on_progress",
                        world
                            .call(
                                &drain_progress_reporter,
                                "__call__",
                                Args::default().with("budget_s", wait_budget.clone()),
                            )
                            .await?,
                    ),
                )
                .await?,
            )
            .await?)
        {
            if world
                .is_true(
                    &world
                        .call(
                            &leave_restart_pending,
                            "__call__",
                            Args::new([pid.clone(), {
                                let mut shown_2 = String::new();
                                shown_2.push_str("Gateway PID ");
                                shown_2 += &shown(world, &pid, ' ', "").await?;
                                Val::from(shown_2)
                            }])
                            .with("start_time", born.clone()),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("⚠ Graceful restart did not complete within ");
                    shown_3 += &shown(
                        world,
                        &call(world, "builtins:int", Args::new([wait_budget.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str("s; forcing a service restart...");
                    Val::from(shown_3)
                }]),
            )
            .await?;
            return Ok(text("restart"));
        }
        let replacement_observed = list(vec![]);
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_wait_for_systemd_service_restart",
                    Args::default()
                        .with("system", system.clone())
                        .with("previous_pid", pid.clone())
                        .with("replacement_observed", replacement_observed.clone()),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&replacement_observed).await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_systemd_service_is_start_limited",
                        Args::default().with("system", system.clone()),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let props = call(
            world,
            "hermes_cli.gateway:_read_systemd_unit_properties",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if !world.is_true(&props).await? {
            return Ok(Val::None);
        }
        let replacement_pid = call(
            world,
            "hermes_cli.gateway:_systemd_main_pid_from_props",
            Args::new([props.clone()]),
        )
        .await?;
        if (contains(
            world,
            &set(
                world,
                vec![text("active"), text("activating"), text("reloading")],
            )
            .await?,
            &world
                .call(&props, "get", Args::new([text("ActiveState")]))
                .await?,
        )
        .await?)
            || (equal(
                world,
                &world
                    .call(&props, "get", Args::new([text("SubState")]))
                    .await?,
                &text("auto-restart"),
            )
            .await?)
            || (!replacement_pid.is_none() && (!equal(world, &replacement_pid, &pid).await?))
        {
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::new([text("⚠ Systemd did not relaunch the gateway after its graceful exit; starting the inactive service...")])).await?;
        Ok(text("start"))
    })
}

/// `hermes_cli.gateway:_systemd_reset_and_run`
fn systemd_reset_and_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let system = locals.take("system");
        let previous_pid = locals.take("previous_pid");
        let svc = call(
            world,
            "hermes_cli.gateway:get_service_name",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![text("reset-failed"), svc.clone()])])
                .with("system", system.clone())
                .with("check", Val::Bool(false))
                .with("timeout", Val::Int(30)),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:_run_systemctl",
                Args::new([list(vec![action.clone(), svc.clone()])])
                    .with("system", system.clone())
                    .with("check", Val::Bool(true))
                    .with("timeout", Val::Int(90)),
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
                &world.look_up("subprocess:CalledProcessError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.gateway:_systemd_error_indicates_start_limit",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.gateway:_systemd_service_is_start_limited",
                                    Args::default().with("system", system.clone()),
                                )
                                .await?,
                            )
                            .await?
                    {
                        call(
                            world,
                            "hermes_cli.gateway:_print_systemd_start_limit_wait",
                            Args::default().with("system", system.clone()),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::None));
                    }
                    return Err(error_2.clone());
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_1 = block(async {
call(world, "builtins:print", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Gateway ");
shown_3 += &shown(world, &call(world, "hermes_cli.gateway:_service_scope_label", Args::new([system.clone()])).await?, ' ', "").await?;
shown_3.push_str(" service is still restarting after 90s; check `hermes gateway status` or logs for final state.");
Val::from(shown_3) }])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.gateway:_wait_for_systemd_service_restart",
            Args::default()
                .with("system", system.clone())
                .with("previous_pid", previous_pid.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:systemd_status`
fn systemd_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deep = locals.take("deep");
        let mut system = locals.take("system");
        let full = locals.take("full");
        system = call(
            world,
            "hermes_cli.gateway:_select_systemd_scope",
            Args::new([system.clone()]),
        )
        .await?;
        let unit_path = call(
            world,
            "hermes_cli.gateway:get_systemd_unit_path",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let svc = call(
            world,
            "hermes_cli.gateway:get_service_name",
            Args::default(),
        )
        .await?;
        let scope_label = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway:_service_scope_label",
                    Args::new([system.clone()]),
                )
                .await?,
                "capitalize",
                Args::default(),
            )
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway:_systemd_cli_bits",
                Args::new([system.clone()]),
            )
            .await?,
        )
        .await?;
        let sudo = part_1;
        let scope_flag = part_2;
        let user_flag = part_3;
        if !(world
            .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.gateway:_print_service_not_installed",
                Args::new([system.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:has_conflicting_systemd_units",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:print_systemd_scope_conflict_warning",
                Args::default(),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:has_legacy_hermes_units",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:print_legacy_unit_warning",
                Args::default(),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:systemd_unit_is_current",
                    Args::default().with("system", system.clone()),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text("⚠ Installed gateway service definition is outdated")]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("  Run: ");
                    shown_4 += &shown(world, &sudo, ' ', "").await?;
                    shown_4.push_str("hermes gateway restart");
                    shown_4 += &shown(world, &scope_flag, ' ', "").await?;
                    shown_4.push_str("  # auto-refreshes the unit");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        let print_scrubbed_output = world
            .look_up("hermes_cli.gateway_status_notes:print_scrubbed_output")
            .await?;
        world
            .call(
                &print_scrubbed_output,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.gateway:_run_systemctl",
                    Args::new([op(
                        world,
                        Op::Add,
                        &list(vec![text("status"), svc.clone(), text("--no-pager")]),
                        &if world.is_true(&full).await? {
                            list(vec![text("-l")])
                        } else {
                            list(vec![])
                        },
                    )
                    .await?])
                    .with("system", system.clone())
                    .with("timeout", Val::Int(10))
                    .all_named(
                        &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                        world,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        let result = call(
            world,
            "hermes_cli.gateway:_run_systemctl",
            Args::new([list(vec![text("is-active"), svc.clone()])])
                .with("system", system.clone())
                .with("timeout", Val::Int(10))
                .all_named(
                    &world.look_up("hermes_cli.gateway:_CAPTURE_TEXT").await?,
                    world,
                )
                .await?,
        )
        .await?;
        if equal(
            world,
            &world
                .call(
                    &world.get(&result, "stdout").await?,
                    "strip",
                    Args::default(),
                )
                .await?,
            &text("active"),
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("✓ ");
                    shown_5 += &shown(world, &scope_label, ' ', "").await?;
                    shown_5.push_str(" gateway service is running");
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
                    shown_6.push_str("✗ ");
                    shown_6 += &shown(world, &scope_label, ' ', "").await?;
                    shown_6.push_str(" gateway service is stopped");
                    Val::from(shown_6)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("  Run: ");
                    shown_7 += &shown(world, &sudo, ' ', "").await?;
                    shown_7.push_str("hermes gateway start");
                    shown_7 += &shown(world, &scope_flag, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
        }
        let configured_user = if world.is_true(&system).await? {
            call(
                world,
                "hermes_cli.gateway:_read_systemd_user_from_unit",
                Args::new([unit_path.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if world.is_true(&configured_user).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("Configured to run as: ");
                    shown_8 += &shown(world, &configured_user, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:_print_runtime_health",
            Args::default(),
        )
        .await?;
        let unit_props = call(
            world,
            "hermes_cli.gateway:_read_systemd_unit_properties",
            Args::default().with("system", system.clone()),
        )
        .await?;
        let active_state = world
            .call(
                &unit_props,
                "get",
                Args::new([text("ActiveState"), text("")]),
            )
            .await?;
        let result_code = world
            .call(&unit_props, "get", Args::new([text("Result"), text("")]))
            .await?;
        if (equal(world, &active_state, &text("activating")).await?)
            && (equal(
                world,
                &world
                    .call(&unit_props, "get", Args::new([text("SubState"), text("")]))
                    .await?,
                &text("auto-restart"),
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  ⏳ Restart pending: systemd is waiting to relaunch the gateway",
                )]),
            )
            .await?;
        } else if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_systemd_unit_is_start_limited",
                    Args::new([unit_props.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  ⏳ Restart pending: systemd is temporarily rate-limiting starts",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("  Run after the start-limit window expires: ");
                    shown_9 += &shown(world, &sudo, ' ', "").await?;
                    shown_9.push_str("hermes gateway restart");
                    shown_9 += &shown(world, &scope_flag, ' ', "").await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("  Or clear it manually: systemctl ");
                    shown_10 += &shown(world, &user_flag, ' ', "").await?;
                    shown_10.push_str("reset-failed ");
                    shown_10 += &shown(world, &svc, ' ', "").await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
        } else if (equal(world, &active_state, &text("failed")).await?)
            && (equal(
                world,
                &world
                    .call(
                        &unit_props,
                        "get",
                        Args::new([text("ExecMainStatus"), text("")]),
                    )
                    .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .look_up("hermes_cli.gateway:GATEWAY_SERVICE_RESTART_EXIT_CODE")
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  ⚠ Planned restart is stuck in systemd failed state (exit 75)",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("  Run: systemctl ");
                    shown_11 += &shown(world, &user_flag, ' ', "").await?;
                    shown_11.push_str("reset-failed ");
                    shown_11 += &shown(world, &svc, ' ', "").await?;
                    shown_11.push_str(" && ");
                    shown_11 += &shown(world, &sudo, ' ', "").await?;
                    shown_11.push_str("hermes gateway start");
                    shown_11 += &shown(world, &scope_flag, ' ', "").await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
        } else if (equal(world, &active_state, &text("failed")).await?)
            && world.is_true(&result_code).await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_12 = String::new();
                    shown_12.push_str("  ⚠ Systemd unit result: ");
                    shown_12 += &shown(world, &result_code, ' ', "").await?;
                    Val::from(shown_12)
                }]),
            )
            .await?;
        }
        if world.is_true(&system).await? {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "✓ System service starts at boot without requiring systemd linger",
                )]),
            )
            .await?;
        } else {
            let [part_13, part_14] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:get_systemd_linger_status",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            let linger_enabled = part_13;
            let linger_detail = part_14;
            if matches!(linger_enabled.clone(), Val::Bool(true)) {
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "✓ Systemd linger is enabled (service survives logout)",
                    )]),
                )
                .await?;
            } else if matches!(linger_enabled.clone(), Val::Bool(false)) {
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "⚠ Systemd linger is disabled (gateway may stop when you log out)",
                    )]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  Run: sudo loginctl enable-linger $USER")]),
                )
                .await?;
            } else if world.is_true(&deep).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("⚠ Could not verify systemd linger (");
                        shown_15 += &shown(world, &linger_detail, ' ', "").await?;
                        shown_15.push_str(")");
                        Val::from(shown_15)
                    }]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "  If you want the gateway user service to survive logout, run:",
                    )]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  sudo loginctl enable-linger $USER")]),
                )
                .await?;
            }
        }
        if world.is_true(&deep).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(world, "builtins:print", Args::new([text("Recent logs:")])).await?;
            let log_cmd = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &list(vec![text("journalctl")]),
                    &if world.is_true(&system).await? {
                        list(vec![])
                    } else {
                        list(vec![text("--user")])
                    },
                )
                .await?,
                &list(vec![
                    text("-u"),
                    svc.clone(),
                    text("-n"),
                    text("20"),
                    text("--no-pager"),
                ]),
            )
            .await?;
            if world.is_true(&full).await? {
                world
                    .call(&log_cmd, "append", Args::new([text("-l")]))
                    .await?;
            }
            call(
                world,
                "subprocess:run",
                Args::new([log_cmd.clone()])
                    .with("timeout", Val::Int(10))
                    .with("check", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_wait_for_gateway_exit`
fn wait_for_gateway_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let force_after = locals.take("force_after");
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let force_deadline = if !force_after.is_none() {
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &force_after,
            )
            .await?
        } else {
            Val::None
        };
        let mut force_sent = Val::Bool(false);
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let pid = world
                .call(
                    &world
                        .look_up("hermes_cli.gateway:gateway_service_writes")
                        .await?,
                    "running_gateway_pid",
                    Args::default(),
                )
                .await?;
            if pid.is_none() {
                return Ok(Val::Bool(true));
            }
            if !force_deadline.is_none()
                && !world.is_true(&force_sent).await?
                && (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &force_deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                let mut done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway:terminate_pid",
                        Args::new([pid.clone()])
                            .with("force", Val::Bool(true))
                            .with(
                                "expected_start_time",
                                world
                                    .call(
                                        &get_process_start_time,
                                        "__call__",
                                        Args::new([pid.clone()]),
                                    )
                                    .await?,
                            ),
                    )
                    .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("⚠ Gateway PID ");
                            shown_2 += &shown(world, &pid, ' ', "").await?;
                            shown_2.push_str(" did not exit gracefully; sent SIGKILL");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_1 {
                    let error_3 = error_3.clone();
                    if takes(
                        world,
                        &error_3,
                        &Val::tuple([
                            world.name("builtins:ProcessLookupError")?,
                            world.name("builtins:PermissionError")?,
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?
                    {
                        done_1 = block(async {
                            return Ok(Flow::Return(Val::Bool(true)));
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                force_sent = Val::Bool(true);
            }
            call(world, "time:sleep", Args::new([Val::Float(0.3)])).await?;
        }
        let remaining_pid = world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_writes")
                    .await?,
                "running_gateway_pid",
                Args::default(),
            )
            .await?;
        if !remaining_pid.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("⚠ Gateway PID ");
                    shown_4 += &shown(world, &remaining_pid, ' ', "").await?;
                    shown_4.push_str(" still running after ");
                    shown_4 += &shown(world, &timeout, ' ', "").await?;
                    shown_4.push_str("s — restart may fail");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_wait_for_tcp_port_free`
fn wait_for_tcp_port_free(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.shared("host");
        let port = locals.shared("port");
        let timeout = locals.take("timeout");
        let port_free = world.closure(
            "hermes_cli.gateway:_wait_for_tcp_port_free.<locals>._port_free",
            &[],
            wait_for_tcp_port_free_port_free,
            vec![],
            &[("host", &host), ("port", &port)],
        );
        call(
            world,
            "hermes_cli.gateway:poll_until",
            Args::new([port_free.clone(), timeout.clone(), Val::Float(0.1)]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_wait_for_tcp_port_free.<locals>._port_free`
fn wait_for_tcp_port_free_port_free(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.shared("host");
        let port = locals.shared("port");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "socket:create_connection",
                Args::new([Val::tuple([host.get(), port.get()])]).with("timeout", Val::Float(0.2)),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                return Ok(Flow::Return(Val::Bool(false)));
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.name("builtins:ConnectionRefusedError")?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.gateway:_wait_for_api_server_port_free`
fn wait_for_api_server_port_free(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let pconfig = world
            .call(
                &world
                    .look_up("hermes_cli.gateway:gateway_service_writes")
                    .await?,
                "api_server_config",
                Args::new([world
                    .look_up("hermes_cli.gateway:load_gateway_config")
                    .await?]),
            )
            .await?;
        if pconfig.is_none()
            || !(world
                .is_true(&world.get(&pconfig, "enabled").await?)
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        let listen_address = world
            .look_up("gateway.platforms.api_server:listen_address")
            .await?;
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &listen_address,
                    "__call__",
                    Args::new([{
                        let first_1 = world.get(&pconfig, "extra").await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    }]),
                )
                .await?,
        )
        .await?;
        let host = part_2;
        let port = part_3;
        let freed = call(
            world,
            "hermes_cli.gateway:_wait_for_tcp_port_free",
            Args::new([host.clone(), port.clone()]).with("timeout", timeout.clone()),
        )
        .await?;
        if !world.is_true(&freed).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("⚠ ");
                    shown_4 += &shown(world, &host, ' ', "").await?;
                    shown_4.push_str(":");
                    shown_4 += &shown(world, &port, ' ', "").await?;
                    shown_4
                        .push_str(" still accepting connections — new api_server may fail to bind");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        Ok(freed.clone())
    })
}

/// `hermes_cli.gateway:_is_official_docker_checkout`
fn is_official_docker_checkout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
                    )
                    .await?,
                    &text("/opt/hermes"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &op(
                                world,
                                Op::Div,
                                &world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?,
                                &text("docker"),
                            )
                            .await?,
                            &text("entrypoint.sh"),
                        )
                        .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.gateway:_running_under_gateway_supervisor`
fn running_under_gateway_supervisor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:is_gateway_supervisor_process",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.gateway:host_multiplexer_serving`
fn host_multiplexer_serving(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let mut done_1 = block(async {
            let host_gateway_serving = world
                .look_up("gateway.host_attach:host_gateway_serving")
                .await?;
            let name = if !profile_name.is_none() {
                profile_name.clone()
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_current_profile_name",
                    Args::default(),
                )
                .await?
            };
            let gateway = world
                .call(
                    &host_gateway_serving,
                    "__call__",
                    Args::new([{
                        let first_2 = name.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("default")
                        }
                    }]),
                )
                .await?;
            if gateway.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let launched_by_other_tenant = world
                .look_up("gateway.host_attach:launched_by_other_tenant")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &launched_by_other_tenant,
                            "__call__",
                            Args::new([
                                world.get(&gateway, "home").await?,
                                call(world, "hermes_cli.gateway:get_hermes_home", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("hermes_cli.gateway:logger").await?,
                        "debug",
                        Args::new([
                            text("Host gateway %s belongs to another Hermes home; not ours"),
                            world.call(&gateway, "describe", Args::default()).await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(gateway.clone()));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Host multiplexer probe failed")])
                                .with("exc_info", error_3.clone()),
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

/// `hermes_cli.gateway:_served_by_another_host_gateway`
fn served_by_another_host_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let gateway = call(
            world,
            "hermes_cli.gateway:host_multiplexer_serving",
            Args::new([profile_name.clone()]),
        )
        .await?;
        if gateway.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let get_process_hermes_home = world
                .look_up("gateway.status:_get_process_hermes_home")
                .await?;
            let same_hermes_home = world.look_up("gateway.status:_same_hermes_home").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &same_hermes_home,
                            "__call__",
                            Args::new([
                                world.get(&gateway, "home").await?,
                                world
                                    .call(&get_process_hermes_home, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Host multiplexer home comparison failed")])
                                .with("exc_info", error_2.clone()),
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
        Ok(gateway.clone())
    })
}

/// `hermes_cli.gateway:named_profile_served_by_running_multiplexer`
fn named_profile_served_by_running_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let mut suffix = Val::None;
        let mut done_1 = block(async {
            suffix = if !profile_name.is_none() {
                profile_name.clone()
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_current_profile_name",
                    Args::default(),
                )
                .await?
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if !world.is_true(&suffix).await? || (equal(world, &suffix, &text("default")).await?) {
            return Ok(Val::Bool(false));
        }
        let gateway = call(
            world,
            "hermes_cli.gateway:host_multiplexer_serving",
            Args::new([suffix.clone()]),
        )
        .await?;
        let mut normalize_profile_name = Val::None;
        if !gateway.is_none() {
            normalize_profile_name = world
                .look_up("hermes_cli.profiles:normalize_profile_name")
                .await?;
            if !equal(
                world,
                &world
                    .call(
                        &normalize_profile_name,
                        "__call__",
                        Args::new([world.get(&gateway, "profile_label").await?]),
                    )
                    .await?,
                &world
                    .call(
                        &normalize_profile_name,
                        "__call__",
                        Args::new([suffix.clone()]),
                    )
                    .await?,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        let mut default_root = Val::None;
        let mut done_3 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            default_root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        let mut done_5 = block(async {
            let live_default_gateway_pid = world
                .look_up("hermes_cli.gateway_multiplex_served:live_default_gateway_pid")
                .await?;
            let recorded_served_profiles = world
                .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
                .await?;
            if world
                .call(&live_default_gateway_pid, "__call__", Args::default())
                .await?
                .is_none()
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            normalize_profile_name = world
                .look_up("hermes_cli.profiles:normalize_profile_name")
                .await?;
            let recorded = world
                .call(
                    &recorded_served_profiles,
                    "__call__",
                    Args::new([default_root.clone()]),
                )
                .await?;
            if !recorded.is_none() {
                return Ok(Flow::Return(Val::Bool(
                    contains(
                        world,
                        &set(world, {
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &recorded).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let p = thing_8;
                                all_6.push(
                                    world
                                        .call(
                                            &normalize_profile_name,
                                            "__call__",
                                            Args::new([p.clone()]),
                                        )
                                        .await?,
                                );
                            }
                            all_6
                        })
                        .await?,
                        &world
                            .call(
                                &normalize_profile_name,
                                "__call__",
                                Args::new([suffix.clone()]),
                            )
                            .await?,
                    )
                    .await?,
                )));
            }
            let explicit_multiplex_flag = world
                .look_up("hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag")
                .await?;
            return Ok(Flow::Return(Val::Bool(matches!(
                world
                    .call(
                        &explicit_multiplex_flag,
                        "__call__",
                        Args::new([default_root.clone()])
                    )
                    .await?,
                Val::Bool(true)
            ))));
        })
        .await;
        if let Err(error_9) = &done_5 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Multiplexer-serving probe failed")])
                                .with("exc_info", error_9.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_served_profile_needs_no_service`
fn served_profile_needs_no_service(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.gateway:_named_profile_refused_under_multiplexer",
                Args::default(),
            )
            .await;
        }
        let profile_is_standalone = world
            .look_up("hermes_cli.profiles:profile_is_standalone")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &profile_is_standalone,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:get_hermes_home",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?
        {
            let standalone_rescan_message = world
                .look_up("gateway.host_attach:standalone_rescan_message")
                .await?;
            call(
                world,
                "hermes_cli.gateway:print_info",
                Args::new([world
                    .call(
                        &standalone_rescan_message,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:_current_profile_name",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.gateway:print_success",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Profile '");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:_current_profile_name",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("' is already served by the default multiplexer.");
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(world, "hermes_cli.gateway:print_info", Args::new([text("  (served now by the running multiplexed gateway — add its bot token and it connects)")])).await?;
        call(
            world,
            "hermes_cli.gateway:print_info",
            Args::new([text(
                "  No standalone gateway service was installed or started.",
            )]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_named_profile_refused_under_multiplexer`
fn named_profile_refused_under_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        if world.is_true(&force).await? {
            return Ok(Val::Bool(false));
        }
        let mut suffix = Val::None;
        let mut standalone = Val::None;
        let mut new_standalone = Val::None;
        let mut done_1 = block(async {
            suffix = call(
                world,
                "hermes_cli.gateway:_current_profile_name",
                Args::default(),
            )
            .await?;
            let profile_name_for_home = world
                .look_up("hermes_constants:profile_name_for_home")
                .await?;
            let profile_is_standalone = world
                .look_up("hermes_cli.profiles:profile_is_standalone")
                .await?;
            standalone = {
                let first_2 = Val::Bool(
                    !contains(
                        world,
                        &Val::tuple([Val::None, text("default")]),
                        &world
                            .call(
                                &profile_name_for_home,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "hermes_cli.gateway:get_hermes_home",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?,
                );
                if world.is_true(&first_2).await? {
                    world
                        .call(
                            &profile_is_standalone,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway:get_hermes_home",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?
                } else {
                    first_2
                }
            };
            new_standalone = Val::Bool(
                (!contains(
                    world,
                    &Val::tuple([Val::None, text("default")]),
                    &world
                        .call(
                            &profile_name_for_home,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway:get_hermes_home",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.gateway:_is_service_installed",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?),
            );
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
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let owner = call(
            world,
            "hermes_cli.gateway:_served_by_another_host_gateway",
            Args::default(),
        )
        .await?;
        let served = {
            let first_4 = Val::Bool(!owner.is_none());
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
                    Args::default(),
                )
                .await?
            }
        };
        if world.is_true(&standalone).await? {
            if !world.is_true(&served).await? {
                return Ok(Val::Bool(false));
            }
            let standalone_rescan_message = world
                .look_up("gateway.host_attach:standalone_rescan_message")
                .await?;
            call(
                world,
                "hermes_cli.gateway:print_error",
                Args::new([world
                    .call(
                        &standalone_rescan_message,
                        "__call__",
                        Args::new([suffix.clone()]),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        if !world.is_true(&served).await? && !world.is_true(&new_standalone).await? {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&served).await? {
            call(
                world,
                "hermes_cli.gateway:print_error",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("The host gateway already serves profile '");
                    shown_5 += &shown(world, &suffix, ' ', "").await?;
                    shown_5.push_str("'.");
                    Val::from(shown_5)
                }]),
            )
            .await?;
            if !owner.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("  ");
                        shown_6 += &shown(
                            world,
                            &world.call(&owner, "describe", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            }
        } else {
            call(
                world,
                "hermes_cli.gateway:print_error",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("Profile '");
                    shown_7 += &shown(world, &suffix, ' ', "").await?;
                    shown_7.push_str("' does not get a gateway of its own.");
                    Val::from(shown_7)
                }]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::new([text("  Exactly one gateway per host is the inbound process for every\n  profile. Starting a separate gateway for this profile would\n  double-bind its platforms (two pollers on one bot token, port\n  conflicts).\n")])).await?;
        if world.is_true(&served).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("  Manage the host gateway instead:")]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("    hermes -p ");
                    shown_8 += &shown(
                        world,
                        &if !owner.is_none() {
                            world.get(&owner, "profile_label").await?
                        } else {
                            text("default")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_8.push_str(" gateway restart");
                    Val::from(shown_8)
                }]),
            )
            .await?;
        } else {
            call(world, "builtins:print", Args::new([text("  Install or start the host gateway from the default profile; it serves this one too:")])).await?;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([text("    hermes gateway install")]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Or fold an existing per-profile fleet onto one host gateway:",
                )]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([text("    hermes gateway migrate --multiplex")]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  A separate per-profile gateway (for a fleet split across UNIX users or a",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("  HERMES_HOME outside profiles/) needs --force:  hermes -p ");
                shown_9 += &shown(world, &suffix, ' ', "").await?;
                shown_9.push_str(" gateway install --force");
                Val::from(shown_9)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        let standalone_deprecation_notice = world
            .look_up("hermes_cli.gateway_multiplex_mode:STANDALONE_DEPRECATION_NOTICE")
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  Temporary compatibility path while multiplexing gaps are closed: set",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("  gateway.standalone: true in ");
                shown_10 += &shown(
                    world,
                    &world
                        .call(
                            &display_hermes_home,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway:get_hermes_home",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str("/config.yaml,");
                Val::from(shown_10)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("  then wait for the host gateway to rescan (<=30s) or send its rescan-profiles control verb.")])).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_11 = String::new();
                shown_11.push_str("  (");
                shown_11 += &shown(world, &standalone_deprecation_notice, ' ', "").await?;
                shown_11.push_str(")");
                Val::from(shown_11)
            }]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_guard_named_profile_under_multiplexer`
fn guard_named_profile_under_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_named_profile_refused_under_multiplexer",
                    Args::default().with("force", force.clone()),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "sys:exit",
            Args::new([world
                .look_up("hermes_cli.gateway:GATEWAY_FATAL_CONFIG_EXIT_CODE")
                .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_host_decision_exit_code`
fn host_decision_exit_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decision = locals.take("decision");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([decision.clone(), text("transient"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return world
                .look_up("hermes_cli.gateway:GATEWAY_SERVICE_RESTART_EXIT_CODE")
                .await;
        }
        world
            .look_up("hermes_cli.gateway:GATEWAY_FATAL_CONFIG_EXIT_CODE")
            .await
    })
}

/// `hermes_cli.gateway:_attach_to_host_gateway_or_guard`
fn attach_to_host_gateway_or_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        let replace = locals.take("replace");
        if world.is_true(&force).await? {
            return Ok(Val::None);
        }
        let mut attach = Val::None;
        let mut refuse = Val::None;
        let mut replace_host = Val::None;
        let mut decision = Val::None;
        let mut done_1 = block(async {
            attach = world.look_up("gateway.host_attach:ATTACH").await?;
            refuse = world.look_up("gateway.host_attach:REFUSE").await?;
            replace_host = world.look_up("gateway.host_attach:REPLACE_HOST").await?;
            let decide = world.look_up("gateway.host_attach:decide").await?;
            decision = world
                .call(
                    &decide,
                    "__call__",
                    Args::new([
                        call(world, "hermes_cli.gateway:get_hermes_home", Args::default()).await?,
                    ])
                    .with("replace", replace.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Host gateway attach probe failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    decision = Val::None;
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
        if !decision.is_none()
            && (equal(
                world,
                &world.get(&decision, "outcome").await?,
                &replace_host,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !decision.is_none()
            && (contains(
                world,
                &Val::tuple([attach.clone(), refuse.clone()]),
                &world.get(&decision, "outcome").await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([world.get(&decision, "message").await?]),
            )
            .await?;
            if equal(world, &world.get(&decision, "outcome").await?, &refuse).await? {
                let code_ = call(
                    world,
                    "hermes_cli.gateway:_host_decision_exit_code",
                    Args::new([decision.clone()]),
                )
                .await?;
                world
                    .call(
                        &world.look_up("hermes_cli.gateway:logger").await?,
                        "warning",
                        Args::new([
                            text("gateway run refused (exit %d): %s"),
                            code_.clone(),
                            world.get(&decision, "message").await?,
                        ]),
                    )
                    .await?;
                call(world, "sys:exit", Args::new([code_.clone()])).await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_running_under_gateway_supervisor",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "sys:exit",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:_host_decision_exit_code",
                        Args::new([decision.clone()]),
                    )
                    .await?]),
                )
                .await?;
            }
            call(world, "sys:exit", Args::new([Val::Int(0)])).await?;
        }
        call(
            world,
            "hermes_cli.gateway:_guard_named_profile_under_multiplexer",
            Args::default().with("force", force.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_guard_supervised_gateway_conflict`
fn guard_supervised_gateway_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let force = locals.take("force");
        if world.is_true(&force).await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_running_under_gateway_supervisor",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_is_service_installed",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut snapshot = Val::None;
        let mut done_1 = block(async {
            snapshot = call(
                world,
                "hermes_cli.gateway:get_gateway_runtime_snapshot",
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
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Supervised-gateway conflict probe failed")])
                                .with("exc_info", error_2.clone()),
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
        if !(world
            .is_true(&world.get(&snapshot, "service_installed").await?)
            .await?
            && world
                .is_true(&world.get(&snapshot, "service_running").await?)
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:print_error",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("A gateway is already running under ");
                shown_3 += &shown(world, &world.get(&snapshot, "manager").await?, ' ', "").await?;
                shown_3.push_str(" for this profile.");
                Val::from(shown_3)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("  Starting another one from a shell leaves an orphan dispatcher that\n  escapes the service, survives restarts, and writes to the same kanban\n  DB concurrently — which can corrupt it. Restart the supervised gateway\n  instead:")])).await?;
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([text("    hermes gateway restart")]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(world, "builtins:print", Args::new([text("  Pass --force to start a foreground gateway anyway (not recommended\n  while the service is running).")])).await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_guard_existing_gateway_process_conflict`
fn guard_existing_gateway_process_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let replace = locals.take("replace");
        if world.is_true(&replace).await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_running_under_gateway_supervisor",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut pid = Val::None;
        let mut done_1 = block(async {
            let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
            pid = world
                .call(&get_running_pid, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Existing-gateway process probe failed")])
                                .with("exc_info", error_2.clone()),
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
        if pid.is_none() {
            let mut done_3 = block(async {
let read_pid_record = world.look_up("gateway.status:_read_pid_record").await?;
let pid_record_belongs_to_current_profile = world.look_up("gateway.status:_pid_record_belongs_to_current_profile").await?;
let stale = world.call(&read_pid_record, "__call__", Args::default()).await?;
if !stale.is_none() && !(world.is_true(&world.call(&pid_record_belongs_to_current_profile, "__call__", Args::new([stale.clone()])).await?).await?) {
world.call(&world.look_up("hermes_cli.gateway:logger").await?, "warning", Args::new([text("PID file belongs to another profile (hermes_home=%s). The old gateway may still be running under that profile."), world.call(&stale, "get", Args::new([text("hermes_home"), text("<unknown>")])).await?])).await?;
}
Ok(Flow::Next)
}).await;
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
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:print_error",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("A gateway is already running (PID ");
                shown_5 += &shown(world, &pid, ' ', "").await?;
                shown_5.push_str("), so your bots are most likely online already.");
                Val::from(shown_5)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text("  Check with `hermes gateway status`.")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  To restart it: `hermes gateway restart`. To stop it: `hermes gateway stop`.",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  To replace it from here: `hermes gateway run --replace`.",
            )]),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_guard_official_docker_root_gateway`
fn guard_official_docker_root_gateway(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("geteuid")]),
                )
                .await?,
            )
            .await?)
            || (!equal(
                world,
                &call(world, "os:geteuid", Args::default()).await?,
                &Val::Int(0),
            )
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:env_var_enabled",
                        Args::new([text("HERMES_ALLOW_ROOT_GATEWAY")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_is_official_docker_checkout",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:print_error",
            Args::new([text(
                "Refusing to run the Hermes gateway as root inside the official Docker image.",
            )]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("  The image entrypoint normally drops privileges to the 'hermes' user. If you override entrypoint in Docker Compose, include /opt/hermes/docker/entrypoint.sh before the Hermes command.")])).await?;
        call(world, "builtins:print", Args::new([text("  Running the gateway as root can leave root-owned files in $HERMES_HOME and break later non-root dashboard/gateway runs.")])).await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  Set HERMES_ALLOW_ROOT_GATEWAY=1 only if you intentionally accept this risk.",
            )]),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_apply_startup_watchdog_config`
fn apply_startup_watchdog_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let env_startup_watchdog = world
                .look_up("hermes_startup_watchdog:ENV_STARTUP_WATCHDOG")
                .await?;
            let env_startup_watchdog_timeout_s = world
                .look_up("hermes_startup_watchdog:ENV_STARTUP_WATCHDOG_TIMEOUT_S")
                .await?;
            let arm_startup_watchdog = world
                .look_up("hermes_startup_watchdog:arm_startup_watchdog")
                .await?;
            let disarm_startup_watchdog = world
                .look_up("hermes_startup_watchdog:disarm_startup_watchdog")
                .await?;
            let startup_watchdog_disabled = world
                .look_up("hermes_startup_watchdog:startup_watchdog_disabled")
                .await?;
            let mut sw_timeout_bridged = Val::Bool(false);
            let mut done_2 = block(async {
                let sw_load_config = world.look_up("hermes_cli.config:load_config").await?;
                let gw_cfg = {
                    let first_3 = world
                        .call(
                            &{
                                let first_4 = world
                                    .call(&sw_load_config, "__call__", Args::default())
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("gateway"), NewDict::default().done()]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                };
                if (!contains(
                    world,
                    &world.look_up("os:environ").await?,
                    &env_startup_watchdog,
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &gw_cfg,
                                    "get",
                                    Args::new([text("startup_watchdog"), Val::Bool(true)]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    let new_5 = text("0");
                    put_item(
                        world,
                        &world.look_up("os:environ").await?,
                        &env_startup_watchdog,
                        new_5,
                    )
                    .await?;
                }
                let sw_timeout = world
                    .call(
                        &gw_cfg,
                        "get",
                        Args::new([text("startup_watchdog_timeout_seconds")]),
                    )
                    .await?;
                if (!contains(
                    world,
                    &world.look_up("os:environ").await?,
                    &env_startup_watchdog_timeout_s,
                )
                .await?)
                    && !sw_timeout.is_none()
                {
                    let new_6 =
                        call(world, "builtins:str", Args::new([sw_timeout.clone()])).await?;
                    put_item(
                        world,
                        &world.look_up("os:environ").await?,
                        &env_startup_watchdog_timeout_s,
                        new_6,
                    )
                    .await?;
                    sw_timeout_bridged = Val::Bool(true);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_2 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if world
                .is_true(
                    &world
                        .call(&startup_watchdog_disabled, "__call__", Args::default())
                        .await?,
                )
                .await?
            {
                world
                    .call(&disarm_startup_watchdog, "__call__", Args::default())
                    .await?;
            } else {
                if world.is_true(&sw_timeout_bridged).await? {
                    world
                        .call(&disarm_startup_watchdog, "__call__", Args::default())
                        .await?;
                }
                world
                    .call(&arm_startup_watchdog, "__call__", Args::default())
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.gateway:_absorb_windows_console_controls`
fn absorb_windows_console_controls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            call(
                world,
                "signal:signal",
                Args::new([
                    world.look_up("signal:SIGINT").await?,
                    world.look_up("signal:SIG_IGN").await?,
                ]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("signal").await?, text("SIGBREAK")]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "signal:signal",
                    Args::new([
                        world
                            .get(&world.look_up("signal").await?, "SIGBREAK")
                            .await?,
                        world.look_up("signal:SIG_IGN").await?,
                    ]),
                )
                .await?;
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let ctypes = world.look_up("ctypes").await?;
            world
                .call(
                    &world.get(&ctypes, "windll.kernel32").await?,
                    "SetConsoleCtrlHandler",
                    Args::new([Val::None, Val::Int(1)]),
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.gateway:_make_exit_diag`
fn make_exit_diag(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = Shared::of(world.look_up("datetime:datetime").await?);
        let _tz = world.look_up("datetime:timezone").await?;
        let exit_diag = world.closure(
            "hermes_cli.gateway:_make_exit_diag.<locals>._exit_diag",
            &[],
            make_exit_diag_exit_diag,
            vec![
                Param {
                    name: "tag",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "extra",
                    kind: "**",
                    default: None,
                },
            ],
            &[("_dt", &dt)],
        );
        Ok(exit_diag.clone())
    })
}

/// `hermes_cli.gateway:_make_exit_diag.<locals>._exit_diag`
fn make_exit_diag_exit_diag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let extra = locals.take("extra");
        let dt = locals.shared("_dt");
        if !equal(
            world,
            &call(
                world,
                "os:environ.get",
                Args::new([text("HERMES_GATEWAY_EXIT_DIAG"), text("1")]),
            )
            .await?,
            &text("1"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let ghh = world.look_up("hermes_constants:get_hermes_home").await?;
            let log_dir = op(
                world,
                Op::Div,
                &world.call(&ghh, "__call__", Args::default()).await?,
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
            let line = {
                let new_2 = NewDict::default();
                new_2.put(
                    text("ts"),
                    world
                        .call(
                            &world
                                .call(
                                    &dt.get(),
                                    "now",
                                    Args::new([world.look_up("hermes_cli.gateway:UTC").await?]),
                                )
                                .await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                );
                new_2.put(text("tag"), tag.clone());
                new_2.put(
                    text("pid"),
                    call(world, "os:getpid", Args::default()).await?,
                );
                new_2.put(
                    text("python"),
                    item(
                        world,
                        &call(world, "sys:version.split", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?,
                );
                new_2.put(text("platform"), world.look_up("sys:platform").await?);
                new_2.all(&extra, world).await?;
                new_2.done()
            };
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([
                    op(world, Op::Div, &log_dir, &text("gateway-exit-diag.log")).await?,
                    text("a"),
                ])
                .with("encoding", text("utf-8")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                world
                    .call(
                        &f,
                        "write",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "json:dumps",
                                Args::new([line.clone()])
                                    .with("default", world.name("builtins:str")?),
                            )
                            .await?,
                            &text("\n"),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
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
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.gateway:_respawn_storm_backoff`
fn respawn_storm_backoff(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
let record_start_and_check_storm = world.look_up("gateway.status:record_start_and_check_storm").await?;
let mut max_starts = Val::Int(5);
let mut win = Val::Float(120.0);
let mut done_2 = block(async {
let load_config = world.look_up("hermes_cli.config:load_config").await?;
let cfg = world.call(&load_config, "__call__", Args::default()).await?;
let gw = if world.is_instance(&cfg, &world.name("builtins:dict")?).await? { world.call(&cfg, "get", Args::new([text("gateway")])).await? } else { Val::None };
let rs = if world.is_instance(&gw, &world.name("builtins:dict")?).await? { world.call(&gw, "get", Args::new([text("respawn_storm")])).await? } else { Val::None };
if world.is_instance(&rs, &world.name("builtins:dict")?).await? {
if world.is_instance(&world.call(&rs, "get", Args::new([text("max_starts")])).await?, &world.name("builtins:int")?).await? {
max_starts = item(world, &rs, &text("max_starts")).await?;
}
if world.is_instance(&world.call(&rs, "get", Args::new([text("window_seconds")])).await?, &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?])).await? {
win = call(world, "builtins:float", Args::new([item(world, &rs, &text("window_seconds")).await?])).await?;
}
}
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
done_2 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut done_4 = block(async {
max_starts = call(world, "builtins:int", Args::new([item(world, &world.look_up("os:environ").await?, &text("HERMES_GATEWAY_MAX_STARTS")).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &Val::tuple([world.name("builtins:KeyError")?, world.name("builtins:ValueError")?])).await? {
done_4 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut done_6 = block(async {
win = call(world, "builtins:float", Args::new([item(world, &world.look_up("os:environ").await?, &text("HERMES_GATEWAY_START_WINDOW_S")).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &Val::tuple([world.name("builtins:KeyError")?, world.name("builtins:ValueError")?])).await? {
done_6 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let storm = if ordered(world, &max_starts, &Val::Int(0), std::cmp::Ordering::is_gt).await? { world.call(&record_start_and_check_storm, "__call__", Args::default().with("max_starts", max_starts.clone()).with("window_s", win.clone())).await? } else { Val::None };
if !storm.is_none() {
world.call(&world.look_up("hermes_cli.gateway:logger").await?, "warning", Args::new([text("Gateway (re)started %d times in %.0fs — backing off %.0fs to break a respawn storm."), world.get(&storm, "count").await?, world.get(&storm, "window_s").await?, world.get(&storm, "backoff_s").await?])).await?;
let mut done_8 = block(async {
let kick_startup_watchdog = world.look_up("hermes_startup_watchdog:kick_startup_watchdog").await?;
world.call(&kick_startup_watchdog, "__call__", Args::default().with("extra_s", world.get(&storm, "backoff_s").await?)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_9) = &done_8 {
let error_9 = error_9.clone();
if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
done_8 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_8? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
call(world, "time:sleep", Args::new([world.get(&storm, "backoff_s").await?])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                let be = Val::from(error_10.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([
                                text("respawn-storm breaker check failed (non-fatal): %s"),
                                be.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:run_gateway`
fn run_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verbose = locals.take("verbose");
        let quiet = locals.take("quiet");
        let mut replace = locals.take("replace");
        let force = locals.take("force");
        let idle_exit = locals.take("idle_exit");
        let sessions_only = locals.take("sessions_only");
        let listen = locals.take("listen");
        let listenaddresserror = world
            .look_up("gateway.webapp_listener:ListenAddressError")
            .await?;
        let resolve_listen_override = world
            .look_up("gateway.webapp_listener:resolve_listen_override")
            .await?;
        let scoped_listen_override = world
            .look_up("gateway.webapp_listener:scoped_listen_override")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &resolve_listen_override,
                    "__call__",
                    Args::new([listen.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &listenaddresserror).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("Error: ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }])
                        .with("file", world.look_up("sys:stderr").await?)
                        .with("flush", Val::Bool(true)),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(2)])).await?;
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
        world
            .call(
                &world.look_up("hermes_cli.gateway:version_info").await?,
                "prefetch_version_info",
                Args::default(),
            )
            .await?;
        let exit_if_handed_to_shell = world
            .look_up("hermes_cli.gateway_windows_unelevated:exit_if_handed_to_shell")
            .await?;
        world
            .call(
                &exit_if_handed_to_shell,
                "__call__",
                Args::new([
                    call(world, "hermes_cli.gateway:_make_exit_diag", Args::default()).await?,
                ]),
            )
            .await?;
        let sessions_only_owner_replaceable = world
            .look_up("hermes_cli.gateway_runtime_replace:sessions_only_owner_replaceable")
            .await?;
        replace = {
            let first_5 = replace.clone();
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let first_4 = Val::Bool(!world.is_true(&sessions_only).await?);
                    if world.is_true(&first_4).await? {
                        world
                            .call(
                                &sessions_only_owner_replaceable,
                                "__call__",
                                Args::default(),
                            )
                            .await?
                    } else {
                        first_4
                    }
                }
            }
        };
        call(
            world,
            "hermes_cli.gateway:_guard_official_docker_root_gateway",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_attach_to_host_gateway_or_guard",
            Args::default()
                .with("force", force.clone())
                .with("replace", replace.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_guard_supervised_gateway_conflict",
            Args::default().with("force", force.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_guard_existing_gateway_process_conflict",
            Args::default().with("replace", replace.clone()),
        )
        .await?;
        let new_6 = if contains(
            world,
            &world.look_up("sys:path").await?,
            &call(
                world,
                "builtins:str",
                Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
            )
            .await?,
        )
        .await?
        {
            list(vec![])
        } else {
            list(vec![
                call(
                    world,
                    "builtins:str",
                    Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
                )
                .await?,
            ])
        };
        put_item(
            world,
            &world.look_up("sys:path").await?,
            &slice(world, Val::None, Val::Int(0), Val::None).await?,
            new_6,
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_apply_startup_watchdog_config",
            Args::default(),
        )
        .await?;
        let begin_process = world
            .look_up("hermes_cli.observability.shared_metrics_process:begin_process")
            .await?;
        world
            .call(&begin_process, "__call__", Args::new([text("gateway")]))
            .await?;
        let stdin_is_tty = call(
            world,
            "builtins:bool",
            Args::new([call(world, "hermes_cli.gateway:_stdin_is_tty", Args::default()).await?]),
        )
        .await?;
        let console_window_attached = call(
            world,
            "hermes_cli.gateway:_windows_console_window_attached",
            Args::default(),
        )
        .await?;
        let breakaway = call(
            world,
            "hermes_cli.gateway:_windows_gateway_breakaway_state",
            Args::default(),
        )
        .await?;
        let absorb = call(
            world,
            "hermes_cli.gateway:_windows_gateway_should_absorb_console_controls",
            Args::default(),
        )
        .await?;
        if world.is_true(&absorb).await? {
            call(
                world,
                "hermes_cli.gateway:_absorb_windows_console_controls",
                Args::default(),
            )
            .await?;
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_linux", Args::default()).await?)
            .await?
            && world
                .is_true(&call(world, "os:environ.get", Args::new([text("INVOCATION_ID")])).await?)
                .await?
        {
            call(
                world,
                "hermes_cli.gateway:_ensure_user_systemd_env",
                Args::default(),
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let mut done_7 = block(async {
                call(
                    world,
                    "hermes_cli.gateway:refresh_systemd_unit_if_needed",
                    Args::default().with("system", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_gateway_detached_env",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            let redact_detached_stdio = world
                .look_up("hermes_logging:redact_detached_stdio")
                .await?;
            world
                .call(&redact_detached_stdio, "__call__", Args::default())
                .await?;
        }
        let start_gateway = world.look_up("gateway.run:start_gateway").await?;
        let exit_after_teardown = world
            .look_up("gateway.run_exit_backstop:exit_after_teardown")
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "┌─────────────────────────────────────────────────────────┐",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "│           ☤ Hermes Gateway Starting...                 │",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "├─────────────────────────────────────────────────────────┤",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "│  Messaging platforms + cron scheduler                    │",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "│  Press Ctrl+C to stop                                   │",
            )]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "└─────────────────────────────────────────────────────────┘",
            )]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let verbosity = if world.is_true(&quiet).await? {
            Val::None
        } else {
            verbose.clone()
        };
        let atexit = world.look_up("atexit").await?;
        let traceback = world.look_up("traceback").await?;
        let exit_diag =
            Shared::of(call(world, "hermes_cli.gateway:_make_exit_diag", Args::default()).await?);
        world
            .call(
                &exit_diag.get(),
                "__call__",
                Args::new([text("gateway.start")])
                    .with("replace", replace.clone())
                    .with("argv", world.look_up("sys:argv").await?)
                    .with("stdin_is_tty", stdin_is_tty.clone())
                    .with("console_window_attached", console_window_attached.clone())
                    .with(
                        "detached",
                        call(
                            world,
                            "hermes_cli.gateway:_gateway_detached_env",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("breakaway", breakaway.clone())
                    .with("absorb_windows_console_controls", absorb.clone()),
            )
            .await?;
        world
            .call(
                &atexit,
                "register",
                Args::new([world.closure(
                    "hermes_cli.gateway:run_gateway.<locals>.<lambda>",
                    &[],
                    run_gateway_lambda,
                    vec![],
                    &[("_exit_diag", &exit_diag)],
                )]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:_respawn_storm_backoff",
            Args::default(),
        )
        .await?;
        let hard_exit_after_gateway_teardown = world.closure(
            "hermes_cli.gateway:run_gateway.<locals>._hard_exit_after_gateway_teardown",
            &[],
            run_gateway_hard_exit_after_gateway_teardown,
            vec![Param {
                name: "code",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut success = Val::Bool(false);
        let mut done_9 = block(async {
            let scope_10 = world
                .call(
                    &scoped_listen_override,
                    "__call__",
                    Args::new([listen.clone()]),
                )
                .await?;
            enter(world, &scope_10).await?;
            let done_11 = block(async {
                success = call(
                    world,
                    "asyncio:run",
                    Args::new([world
                        .call(
                            &exit_after_teardown,
                            "__call__",
                            Args::new([start_gateway.clone()])
                                .with("replace", replace.clone())
                                .with("force", force.clone())
                                .with("verbosity", verbosity.clone())
                                .with("idle_exit", idle_exit.clone())
                                .with("sessions_only", sessions_only.clone()),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_10, done_11).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            world
                .call(
                    &exit_diag.get(),
                    "__call__",
                    Args::new([text("asyncio.run.returned")]).with("success", success.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_9 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:KeyboardInterrupt")?).await? {
                done_9 = block(async {
                    world
                        .call(
                            &exit_diag.get(),
                            "__call__",
                            Args::new([text("asyncio.run.KeyboardInterrupt")]).with(
                                "traceback",
                                world
                                    .call(&traceback, "format_exc", Args::default())
                                    .await?,
                            ),
                        )
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("\nGateway stopped.")]),
                    )
                    .await?;
                    world
                        .call(
                            &hard_exit_after_gateway_teardown,
                            "__call__",
                            Args::new([Val::Int(0)]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_12, &world.name("builtins:SystemExit")?).await? {
                let e = Val::from(error_12.clone());
                done_9 = block(async {
                    world
                        .call(
                            &exit_diag.get(),
                            "__call__",
                            Args::new([text("asyncio.run.SystemExit")])
                                .with("code", world.get(&e, "code").await?)
                                .with(
                                    "traceback",
                                    world
                                        .call(&traceback, "format_exc", Args::default())
                                        .await?,
                                ),
                        )
                        .await?;
                    world
                        .call(
                            &hard_exit_after_gateway_teardown,
                            "__call__",
                            Args::new([if world.get(&e, "code").await?.is_none() {
                                Val::Int(0)
                            } else {
                                if world
                                    .is_instance(
                                        &world.get(&e, "code").await?,
                                        &world.name("builtins:int")?,
                                    )
                                    .await?
                                {
                                    world.get(&e, "code").await?
                                } else {
                                    Val::Int(1)
                                }
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_12, &world.name("builtins:BaseException")?).await? {
                let e = Val::from(error_12.clone());
                done_9 = block(async {
                    world
                        .call(
                            &exit_diag.get(),
                            "__call__",
                            Args::new([text("asyncio.run.exception")])
                                .with(
                                    "exc_type",
                                    world
                                        .get(
                                            &call(world, "builtins:type", Args::new([e.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                )
                                .with(
                                    "exc_repr",
                                    call(world, "builtins:repr", Args::new([e.clone()])).await?,
                                )
                                .with(
                                    "traceback",
                                    world
                                        .call(&traceback, "format_exc", Args::default())
                                        .await?,
                                ),
                        )
                        .await?;
                    return Err(error_12.clone());
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&success).await? {
            world
                .call(
                    &exit_diag.get(),
                    "__call__",
                    Args::new([text("gateway.exit_nonzero")]),
                )
                .await?;
            world
                .call(
                    &hard_exit_after_gateway_teardown,
                    "__call__",
                    Args::new([Val::Int(1)]),
                )
                .await?;
        }
        world
            .call(
                &exit_diag.get(),
                "__call__",
                Args::new([text("gateway.exit_clean")]),
            )
            .await?;
        world
            .call(
                &hard_exit_after_gateway_teardown,
                "__call__",
                Args::new([Val::Int(0)]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:run_gateway.<locals>.<lambda>`
fn run_gateway_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exit_diag = locals.shared("_exit_diag");
        Ok(world
            .call(
                &exit_diag.get(),
                "__call__",
                Args::new([text("atexit.hook")]).with(
                    "sys_exc",
                    call(
                        world,
                        "builtins:repr",
                        Args::new([call(world, "sys:exc_info", Args::default()).await?]),
                    )
                    .await?,
                ),
            )
            .await?)
    })
}

/// `hermes_cli.gateway:run_gateway.<locals>._hard_exit_after_gateway_teardown`
fn run_gateway_hard_exit_after_gateway_teardown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let exit_after_graceful_shutdown = world
            .look_up("gateway.run:_exit_after_graceful_shutdown")
            .await?;
        world
            .call(
                &exit_after_graceful_shutdown,
                "__call__",
                Args::new([code_.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_runtime_health_lines`
fn runtime_health_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut read_runtime_status = Val::None;
        let mut runtime_status_heartbeat_age_s = Val::None;
        let mut runtime_status_is_stale = Val::None;
        let mut runtime_status_pid_is_live = Val::None;
        let mut done_1 = block(async {
            read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            runtime_status_heartbeat_age_s = world
                .look_up("gateway.status:runtime_status_heartbeat_age_s")
                .await?;
            runtime_status_is_stale = world
                .look_up("gateway.status:runtime_status_is_stale")
                .await?;
            runtime_status_pid_is_live = world
                .look_up("gateway.status:runtime_status_pid_is_live")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let state = world
            .call(&read_runtime_status, "__call__", Args::default())
            .await?;
        if !world.is_true(&state).await? {
            return Ok(list(vec![]));
        }
        let gateway_state = world
            .call(&state, "get", Args::new([text("gateway_state")]))
            .await?;
        let exit_reason = world
            .call(&state, "get", Args::new([text("exit_reason")]))
            .await?;
        let lines = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_6 = world
                                .call(
                                    &state,
                                    "get",
                                    Args::new([text("platforms"), NewDict::default().done()]),
                                )
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_5).await?;
                let platform = part_7;
                let pdata = part_8;
                if !(equal(
                    world,
                    &world
                        .call(&pdata, "get", Args::new([text("state")]))
                        .await?,
                    &text("fatal"),
                )
                .await?)
                {
                    continue;
                }
                all_3.push({
                    let mut shown_9 = String::new();
                    shown_9.push_str("⚠ ");
                    shown_9 += &shown(world, &platform, ' ', "").await?;
                    shown_9.push_str(": ");
                    shown_9 += &shown(
                        world,
                        &{
                            let first_10 = world
                                .call(&pdata, "get", Args::new([text("error_message")]))
                                .await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                text("unknown error")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                });
            }
            all_3
        });
        if (contains(
            world,
            &Val::tuple([
                text("running"),
                text("degraded"),
                text("starting"),
                text("draining"),
            ]),
            &gateway_state,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &runtime_status_is_stale,
                            "__call__",
                            Args::new([state.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            if !(world
                .is_true(
                    &world
                        .call(
                            &runtime_status_pid_is_live,
                            "__call__",
                            Args::new([state.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                world.call(&lines, "append", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("⚠ Stale gateway_state.json: recorded state '");
shown_11 += &shown(world, &gateway_state, ' ', "").await?;
shown_11.push_str("' but the recorded process is gone (likely an ungraceful shutdown)");
Val::from(shown_11) }])).await?;
                return Ok(lines.clone());
            }
            let age = world
                .call(
                    &runtime_status_heartbeat_age_s,
                    "__call__",
                    Args::new([state.clone()]),
                )
                .await?;
            if (!equal(world, &gateway_state, &text("draining")).await?) && !age.is_none() {
                world.call(&lines, "append", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("⚠ Gateway heartbeat stale: housekeeping has not refreshed gateway_state.json for ");
shown_12 += &shown(world, &age, ' ', "").await?;
shown_12.push_str(" s (event loop or housekeeping wedged; pid ");
shown_12 += &shown(world, &world.call(&state, "get", Args::new([text("pid")])).await?, ' ', "").await?;
shown_12.push_str(" alive) — restart the gateway");
Val::from(shown_12) }])).await?;
            }
        }
        if (equal(world, &gateway_state, &text("startup_failed")).await?)
            && world.is_true(&exit_reason).await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("⚠ Last startup issue: ");
                        shown_13 += &shown(world, &exit_reason, ' ', "").await?;
                        Val::from(shown_13)
                    }]),
                )
                .await?;
        } else if (equal(world, &gateway_state, &text("degraded")).await?)
            && world.is_true(&exit_reason).await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_14 = String::new();
                        shown_14.push_str("⚠ Gateway exited degraded: ");
                        shown_14 += &shown(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.gateway:_WATCHDOG_EXIT_REASONS")
                                        .await?,
                                    "get",
                                    Args::new([exit_reason.clone(), exit_reason.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_14)
                    }]),
                )
                .await?;
        } else if equal(world, &gateway_state, &text("draining")).await? {
            let action = if world
                .is_true(
                    &world
                        .call(&state, "get", Args::new([text("restart_requested")]))
                        .await?,
                )
                .await?
            {
                text("restart")
            } else {
                text("shutdown")
            };
            let parse_active_agents = world.look_up("gateway.status:parse_active_agents").await?;
            let count = world
                .call(
                    &parse_active_agents,
                    "__call__",
                    Args::new([world
                        .call(&state, "get", Args::new([text("active_agents")]))
                        .await?]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("⏳ Gateway draining for ");
                        shown_15 += &shown(world, &action, ' ', "").await?;
                        shown_15.push_str(" (");
                        shown_15 += &shown(world, &count, ' ', "").await?;
                        shown_15.push_str(" active agent(s))");
                        Val::from(shown_15)
                    }]),
                )
                .await?;
            let work = world
                .call(&state, "get", Args::new([text("active_work")]))
                .await?;
            if world
                .is_instance(&work, &world.name("builtins:list")?)
                .await?
                && world.is_true(&work).await?
            {
                let describe_active_work_unit = world
                    .look_up("hermes_cli.update_cmd_drain_report:describe_active_work_unit")
                    .await?;
                world
                    .call(
                        &lines,
                        "extend",
                        Args::new([list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(world, &work).await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let u = thing_18;
                                if !(world.is_instance(&u, &world.name("builtins:dict")?).await?) {
                                    continue;
                                }
                                all_16.push({
                                    let mut shown_19 = String::new();
                                    shown_19.push_str("     • ");
                                    shown_19 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &describe_active_work_unit,
                                                "__call__",
                                                Args::new([u.clone()]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_19)
                                });
                            }
                            all_16
                        })]),
                    )
                    .await?;
            }
        } else if (equal(world, &gateway_state, &text("stopped")).await?)
            && world.is_true(&exit_reason).await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_20 = String::new();
                        shown_20.push_str("⚠ Last shutdown reason: ");
                        shown_20 += &shown(world, &exit_reason, ' ', "").await?;
                        Val::from(shown_20)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.gateway:_print_info_lines`
fn print_info_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(
                world,
                "hermes_cli.gateway:print_info",
                Args::new([line.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_running_under_s6`
fn running_under_s6(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let detect_service_manager = world
            .look_up("hermes_cli.service_manager:detect_service_manager")
            .await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&detect_service_manager, "__call__", Args::default())
                    .await?,
                &text("s6"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_systemd_unit_installed`
fn systemd_unit_installed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 =
                Each::of(world, &Val::tuple([Val::Bool(false), Val::Bool(true)])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway:get_systemd_unit_path",
                                    Args::default().with("system", s.clone()),
                                )
                                .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                    && (world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway:gateway_service_owner")
                                .await?,
                            "foreign_systemd_unit_home",
                            Args::new([s.clone()]),
                        )
                        .await?
                        .is_none()))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.gateway:_is_service_installed`
fn is_service_installed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            !call(
                world,
                "hermes_cli.gateway:_installed_service_kind",
                Args::default(),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `hermes_cli.gateway:_is_service_running`
fn is_service_running(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let first_1 = call(
                    world,
                    "hermes_cli.gateway:_systemd_unit_is_active",
                    Args::new([Val::Bool(false)]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.gateway:_systemd_unit_is_active",
                        Args::new([Val::Bool(true)]),
                    )
                    .await?
                }
            });
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:get_launchd_plist_path",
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
            let mut done_2 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.gateway:_launchd_service_registered",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:get_launchd_label",
                            Args::default(),
                        )
                        .await?])
                        .with("timeout", Val::Int(10)),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &world.look_up("subprocess:TimeoutExpired").await?,
                )
                .await?
                {
                    done_2 = block(async {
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
        }
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:find_gateway_pids",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_print_indented`
fn print_indented(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let emit = locals.take("emit");
        let mut each_1 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            world
                .call(
                    &emit,
                    "__call__",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("  ");
                        shown_3 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_service_backend`
fn service_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let windows = locals.take("windows");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("systemd"));
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
            .await?
        {
            return Ok(text("launchd"));
        }
        if world.is_true(&windows).await?
            && world
                .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
                .await?
        {
            return Ok(text("windows"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_dispatch_via_service_manager_if_s6`
fn dispatch_via_service_manager_if_s6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let mut profile = locals.take("profile");
        let gatewaynotregisterederror = world
            .look_up("hermes_cli.service_manager:GatewayNotRegisteredError")
            .await?;
        let detect_service_manager = world
            .look_up("hermes_cli.service_manager:detect_service_manager")
            .await?;
        let get_service_manager = world
            .look_up("hermes_cli.service_manager:get_service_manager")
            .await?;
        let register_unregistered_profile_gateway = world
            .look_up("hermes_cli.service_manager:register_unregistered_profile_gateway")
            .await?;
        if !equal(
            world,
            &world
                .call(&detect_service_manager, "__call__", Args::default())
                .await?,
            &text("s6"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if profile.is_none() {
            profile = call(
                world,
                "hermes_cli.gateway:_current_profile_name",
                Args::default(),
            )
            .await?;
        }
        let mgr = world
            .call(&get_service_manager, "__call__", Args::default())
            .await?;
        if !contains(
            world,
            &Val::tuple([text("start"), text("stop"), text("restart")]),
            &action,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let service = {
            let mut shown_1 = String::new();
            shown_1.push_str("gateway-");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            Val::from(shown_1)
        };
        let mut done_2 = block(async {
            let mut done_3 = block(async {
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([mgr.clone(), action.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::new([service.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &gatewaynotregisterederror).await? {
                    done_3 = block(async {
                        if (!equal(world, &action, &text("start")).await?)
                            || !(world
                                .is_true(
                                    &world
                                        .call(
                                            &register_unregistered_profile_gateway,
                                            "__call__",
                                            Args::new([mgr.clone(), profile.clone()]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            return Err(error_4.clone());
                        }
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("✓ registered the s6 gateway slot for profile ");
                                shown_5 += &shown(world, &profile, 'r', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                        world
                            .call(&mgr, "start", Args::new([service.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_2 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("✗ ");
                            shown_7 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_dispatch_all_via_service_manager_if_s6`
fn dispatch_all_via_service_manager_if_s6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let detect_service_manager = world
            .look_up("hermes_cli.service_manager:detect_service_manager")
            .await?;
        let get_service_manager = world
            .look_up("hermes_cli.service_manager:get_service_manager")
            .await?;
        if (!equal(
            world,
            &world
                .call(&detect_service_manager, "__call__", Args::default())
                .await?,
            &text("s6"),
        )
        .await?)
            || (!contains(world, &Val::tuple([text("stop"), text("restart")]), &action).await?)
        {
            return Ok(Val::Bool(false));
        }
        let mgr = world
            .call(&get_service_manager, "__call__", Args::default())
            .await?;
        let profiles = world
            .call(&mgr, "list_profile_gateways", Args::default())
            .await?;
        if !world.is_true(&profiles).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("✗ No profile gateways registered under s6")]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let fn_ = if equal(world, &action, &text("stop")).await? {
            world.get(&mgr, "stop").await?
        } else {
            world.get(&mgr, "restart").await?
        };
        let errors = list(vec![]);
        let mut profile = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(world, &profiles).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            profile = thing_2;
            let mut done_3 = block(async {
                world
                    .call(
                        &fn_,
                        "__call__",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("gateway-");
                            shown_4 += &shown(world, &profile, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_5.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &errors,
                                "append",
                                Args::new([Val::tuple([profile.clone(), exc.clone()])]),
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
        let succeeded = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([profiles.clone()])).await?,
            &call(world, "builtins:len", Args::new([errors.clone()])).await?,
        )
        .await?;
        let verb = if equal(world, &action, &text("stop")).await? {
            text("stopped")
        } else {
            text("restarted")
        };
        if world.is_true(&succeeded).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("✓ ");
                    shown_6 += &shown(
                        world,
                        &world.call(&verb, "capitalize", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(" ");
                    shown_6 += &shown(world, &succeeded, ' ', "").await?;
                    shown_6.push_str(" profile gateway(s) under s6");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        let mut each_7 = Each::of(world, &errors).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            profile = part_9;
            exc = part_10;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("✗ Could not ");
                    shown_11 += &shown(world, &action, ' ', "").await?;
                    shown_11.push_str(" gateway-");
                    shown_11 += &shown(world, &profile, ' ', "").await?;
                    shown_11.push_str(": ");
                    shown_11 += &shown(world, &exc, ' ', "").await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:gateway_command`
fn gateway_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway:_gateway_command_inner",
                    Args::new([args_.clone()]),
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
                &world
                    .look_up("hermes_cli.gateway:UserSystemdUnavailableError")
                    .await?,
            )
            .await?
            {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.gateway:print_error",
                        Args::new([text("User systemd not reachable:")]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_indented",
                        Args::new([call(world, "builtins:str", Args::new([e.clone()])).await?]),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world
                    .look_up("hermes_cli.gateway:SystemScopeRequiresRootError")
                    .await?,
            )
            .await?
            {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(world, "builtins:str", Args::new([e.clone()])).await?]),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("subprocess:CalledProcessError").await?,
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    let explain_service_failure = world
                        .look_up("hermes_cli.gateway_command_errors:explain_service_failure")
                        .await?;
                    let lines = world
                        .call(&explain_service_failure, "__call__", Args::new([e.clone()]))
                        .await?;
                    if lines.is_none() {
                        return Err(error_2.clone());
                    }
                    call(
                        world,
                        "hermes_cli.gateway:print_error",
                        Args::new([item(world, &lines, &Val::Int(0)).await?]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_indented",
                        Args::new([world
                            .call(
                                &text("\n"),
                                "join",
                                Args::new([item(
                                    world,
                                    &lines,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?]),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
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

/// `hermes_cli.gateway:_maybe_redirect_run_to_s6_supervision`
fn maybe_redirect_run_to_s6_supervision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let no_supervise = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("no_supervise"), Val::Bool(false)]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    contains(
                        world,
                        &Val::tuple([text("1"), text("true"), text("yes")]),
                        &world
                            .call(
                                &call(
                                    world,
                                    "os:environ.get",
                                    Args::new([text("HERMES_GATEWAY_NO_SUPERVISE"), text("")]),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?,
                )
            }
        };
        if world.is_true(&no_supervise).await?
            || world
                .is_true(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_S6_SUPERVISED_CHILD")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if !call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("listen"), Val::None]),
        )
        .await?
        .is_none()
        {
            let detect_service_manager = world
                .look_up("hermes_cli.service_manager:detect_service_manager")
                .await?;
            if equal(
                world,
                &world
                    .call(&detect_service_manager, "__call__", Args::default())
                    .await?,
                &text("s6"),
            )
            .await?
            {
                call(world, "builtins:print", Args::new([text("Error: --listen cannot be used with s6 supervision redirect (s6 runs the fixed supervised slot).\nPass --no-supervise (or HERMES_GATEWAY_NO_SUPERVISE=1) to run in the foreground with --listen,\nor set webapp.host and webapp.port in config.yaml for the supervised gateway.")]).with("file", world.look_up("sys:stderr").await?).with("flush", Val::Bool(true))).await?;
                call(world, "sys:exit", Args::new([Val::Int(2)])).await?;
            }
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_dispatch_via_service_manager_if_s6",
                    Args::new([text("start")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let disarm_startup_watchdog = world
            .look_up("hermes_startup_watchdog:disarm_startup_watchdog")
            .await?;
        world
            .call(&disarm_startup_watchdog, "__call__", Args::default())
            .await?;
        call(world, "builtins:print", Args::new([text("→ gateway is now running under s6 supervision (auto-restart on crash,\n  dashboard supervised alongside if HERMES_DASHBOARD is set).\n  This is the recommended setup for the s6 container image — the\n  gateway will keep running even if it crashes.\n  Use `--no-supervise` (or HERMES_GATEWAY_NO_SUPERVISE=1) to opt out\n  and get the pre-s6 foreground behavior instead.")]).with("file", world.look_up("sys:stderr").await?).with("flush", Val::Bool(true))).await?;
        let mut done_2 = block(async {
            call(
                world,
                "os:execvp",
                Args::new([text("sleep"), list(vec![text("sleep"), text("infinity")])]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
call(world, "builtins:print", Args::new([text("→ `sleep` is unavailable; keeping the s6 CMD process alive in-process until the container is stopped.")]).with("file", world.look_up("sys:stderr").await?).with("flush", Val::Bool(true))).await?;
call(world, "hermes_cli.gateway:_block_until_terminated", Args::default()).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway:_block_until_terminated`
fn block_until_terminated(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "signal:signal",
            Args::new([
                world.look_up("signal:SIGTERM").await?,
                world.closure(
                    "hermes_cli.gateway:_block_until_terminated.<locals>.<lambda>",
                    &[],
                    block_until_terminated_lambda,
                    vec![
                        Param {
                            name: "signum",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "_frame",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[],
                ),
            ]),
        )
        .await?;
        let pause = call(
            world,
            "builtins:getattr",
            Args::new([world.look_up("signal").await?, text("pause"), Val::None]),
        )
        .await?;
        if !pause.is_none() {
            loop {
                world.call(&pause, "__call__", Args::default()).await?;
            }
        } else {
            let threading = world.look_up("threading").await?;
            world
                .call(
                    &world.call(&threading, "Event", Args::default()).await?,
                    "wait",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_block_until_terminated.<locals>.<lambda>`
fn block_until_terminated_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let signum = locals.take("signum");
        Ok(call(
            world,
            "sys:exit",
            Args::new([op(world, Op::Add, &Val::Int(128), &signum).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.gateway:_installed_service_kind_for`
fn installed_service_kind_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let windows = locals.take("windows");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_systemd_unit_installed",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("systemd"));
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway:get_launchd_plist_path",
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
            return Ok(text("launchd"));
        }
        Ok(
            if world
                .is_true(&world.call(&windows, "__call__", Args::default()).await?)
                .await?
            {
                text("windows")
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway:_installed_service_kind`
fn installed_service_kind(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway:_installed_service_kind_for",
            Args::new([world.closure(
                "hermes_cli.gateway:_installed_service_kind.<locals>.<lambda>",
                &[],
                installed_service_kind_lambda,
                vec![],
                &[],
            )]),
        )
        .await
    })
}

/// `hermes_cli.gateway:_installed_service_kind.<locals>.<lambda>`
fn installed_service_kind_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "hermes_cli.gateway:is_windows", Args::default()).await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &call(world, "hermes_cli.gateway:_gw_windows", Args::default()).await?,
                        "is_installed",
                        Args::default(),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.gateway:_stop_installed_service`
fn stop_installed_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let mut kind = Val::None;
        if {
            kind = call(
                world,
                "hermes_cli.gateway:_installed_service_kind",
                Args::default(),
            )
            .await?;
            kind.clone()
        }
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let stop_errors = if equal(world, &kind, &text("windows")).await? {
            Val::tuple([
                world.look_up("subprocess:CalledProcessError").await?,
                world.name("builtins:RuntimeError")?,
            ])
        } else {
            Val::tuple([world.look_up("subprocess:CalledProcessError").await?])
        };
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:_service_call",
                Args::new([kind.clone(), text("stop"), system.clone()]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &stop_errors).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let first_3 = world
                            .call(
                                &world
                                    .look_up("hermes_cli.gateway:gateway_service_writes")
                                    .await?,
                                "refuse_unconfirmed_stop",
                                Args::new([call(
                                    world,
                                    "hermes_cli.gateway:get_service_name",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Bool(false)
                        }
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_refuse_from_inside_gateway`
fn refuse_from_inside_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let reason = locals.take("reason");
        let is_supervised_gateway_process = world
            .look_up("gateway.systemd_scope:_is_supervised_gateway_process")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_supervised_gateway_process, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            call(world, "hermes_cli.gateway:print_error", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Refusing to ");
shown_1 += &shown(world, &verb, ' ', "").await?;
shown_1.push_str(" the gateway from inside the gateway process.\nThis command was blocked to prevent ");
shown_1 += &shown(world, &reason, ' ', "").await?;
shown_1.push_str(".\nUse `hermes gateway ");
shown_1 += &shown(world, &verb, ' ', "").await?;
shown_1.push_str("` from a shell outside the running gateway.");
Val::from(shown_1) }])).await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_lines`
fn print_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_print_runtime_health`
fn print_runtime_health(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime_lines = call(
            world,
            "hermes_cli.gateway:_runtime_health_lines",
            Args::default(),
        )
        .await?;
        if world.is_true(&runtime_lines).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([text("Recent gateway health:")]),
            )
            .await?;
            let mut each_1 = Each::of(world, &runtime_lines).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let line = thing_2;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("  ");
                        shown_3 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_run`
fn cmd_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let listen = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("listen"), Val::None]),
        )
        .await?;
        if !listen.is_none() {
            let listenaddresserror = world
                .look_up("gateway.webapp_listener:ListenAddressError")
                .await?;
            let parse_listen_address = world
                .look_up("gateway.webapp_listener:parse_listen_address")
                .await?;
            let mut done_1 = block(async {
                world
                    .call(
                        &parse_listen_address,
                        "__call__",
                        Args::new([listen.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &listenaddresserror).await? {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Error: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }])
                            .with("file", world.look_up("sys:stderr").await?)
                            .with("flush", Val::Bool(true)),
                        )
                        .await?;
                        call(world, "sys:exit", Args::new([Val::Int(2)])).await?;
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
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_maybe_redirect_run_to_s6_supervision",
                    Args::new([args_.clone()]),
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
                    "builtins:getattr",
                    Args::new([args_.clone(), text("external_supervisor"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            let new_4 = text("1");
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &world
                    .look_up("hermes_cli.gateway:EXTERNAL_GATEWAY_SUPERVISOR_ENV")
                    .await?,
                new_4,
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:run_gateway",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("verbose"), Val::Int(0)]),
            )
            .await?])
            .with(
                "quiet",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("quiet"), Val::Bool(false)]),
                )
                .await?,
            )
            .with(
                "replace",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("replace"), Val::Bool(false)]),
                )
                .await?,
            )
            .with(
                "force",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("force"), Val::Bool(false)]),
                )
                .await?,
            )
            .with(
                "idle_exit",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("idle_exit"), Val::Bool(false)]),
                )
                .await?,
            )
            .with(
                "sessions_only",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("sessions_only"), Val::Bool(false)]),
                )
                .await?,
            )
            .all_named(
                &if !listen.is_none() {
                    {
                        let new_5 = NewDict::default();
                        new_5.put(text("listen"), listen.clone());
                        new_5.done()
                    }
                } else {
                    NewDict::default().done()
                },
                world,
            )
            .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_setup`
fn cmd_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "hermes_cli.gateway:gateway_setup", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_no_backend_exit`
fn no_backend_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subcommand = locals.take("subcommand");
        let reason = locals.take("reason");
        let [part_1, part_2] = unpack_rest(
            world,
            &item(
                world,
                &world
                    .look_up("hermes_cli.gateway:_NO_BACKEND_MESSAGES")
                    .await?,
                &Val::tuple([subcommand.clone(), reason.clone()]),
            )
            .await?,
            1,
        )
        .await?;
        let code_ = part_1;
        let lines = part_2;
        call(
            world,
            "hermes_cli.gateway:_print_lines",
            Args::default().all(&lines, world).await?,
        )
        .await?;
        if !code_.is_none() {
            call(world, "sys:exit", Args::new([code_.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_is_apt_termux_install`
fn is_apt_termux_install(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let steward_apt_termux = world
            .look_up("hermes_cli.steward:STEWARD_APT_TERMUX")
            .await?;
        let sealed_steward = world.look_up("hermes_cli.steward:sealed_steward").await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &sealed_steward,
                        "__call__",
                        Args::new([world.look_up("hermes_cli.gateway:PROJECT_ROOT").await?]),
                    )
                    .await?,
                &steward_apt_termux,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway:_service_mgmt_blocked`
fn service_mgmt_blocked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "hermes_cli.gateway:is_termux", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_is_apt_termux_install",
                    Args::default(),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway:_handle_no_backend`
fn handle_no_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subcommand = locals.take("subcommand");
        let wsl = locals.take("wsl");
        let s6 = locals.take("s6");
        let mut reason = Val::None;
        if world.is_true(&wsl).await?
            && world
                .is_true(&call(world, "hermes_cli.gateway:is_wsl", Args::default()).await?)
                .await?
        {
            reason = text("wsl");
        } else if world
            .is_true(&call(world, "hermes_cli.gateway:is_container", Args::default()).await?)
            .await?
        {
            reason = if world.is_true(&s6).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway:_running_under_s6",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?
            {
                text("s6")
            } else {
                text("container")
            };
        } else {
            reason = text("unsupported");
        }
        call(
            world,
            "hermes_cli.gateway:_no_backend_exit",
            Args::new([subcommand.clone(), reason.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_install_systemd_from_cli`
fn install_systemd_from_cli(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let force = locals.take("force");
        let system = locals.take("system");
        let run_as_user = locals.take("run_as_user");
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_wsl", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:print_warning",
                Args::new([text(
                    "WSL detected — systemd services may not survive WSL restarts.",
                )]),
            )
            .await?;
            call(world, "hermes_cli.gateway:_print_info_lines", Args::new([text("  Consider running in foreground instead: hermes gateway run"), text("  Or use tmux/screen for persistence: tmux new -s hermes 'hermes gateway run'")])).await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        let non_interactive = Shared::of(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("sys:stdin").await?, text("isatty")]),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
                    .await?),
        ));
        let flag = world.closure(
            "hermes_cli.gateway:_install_systemd_from_cli.<locals>._flag",
            &[],
            install_systemd_from_cli_flag,
            vec![
                Param {
                    name: "name",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "question",
                    kind: "",
                    default: None,
                },
            ],
            &[("args", &args_), ("non_interactive", &non_interactive)],
        );
        let start_now = world
            .call(
                &flag,
                "__call__",
                Args::new([
                    text("start_now"),
                    text("Start the gateway now after installing the service?"),
                ]),
            )
            .await?;
        let start_on_login = world
            .call(
                &flag,
                "__call__",
                Args::new([
                    text("start_on_login"),
                    text("Start the gateway automatically on login/boot with systemd?"),
                ]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway:systemd_install",
            Args::default()
                .with("force", force.clone())
                .with("system", system.clone())
                .with("run_as_user", run_as_user.clone())
                .with("enable_on_startup", start_on_login.clone())
                .with("non_interactive", non_interactive.get())
                .with(
                    "force_unit_path",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.get(), text("force_unit_path"), Val::Bool(false)]),
                    )
                    .await?,
                ),
        )
        .await?;
        if world.is_true(&start_now).await? {
            call(
                world,
                "hermes_cli.gateway:systemd_start",
                Args::default().with("system", system.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_install_systemd_from_cli.<locals>._flag`
fn install_systemd_from_cli_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let question = locals.take("question");
        let args_ = locals.shared("args");
        let non_interactive = locals.shared("non_interactive");
        let value = call(
            world,
            "builtins:getattr",
            Args::new([args_.get(), name.clone(), Val::None]),
        )
        .await?;
        if !value.is_none() {
            return Ok(value.clone());
        }
        Ok(if !world.is_true(&non_interactive.get()).await? {
            call(
                world,
                "hermes_cli.gateway:prompt_yes_no",
                Args::new([question.clone(), Val::Bool(true)]),
            )
            .await?
        } else {
            Val::Bool(true)
        })
    })
}

/// `hermes_cli.gateway:_cmd_install`
fn cmd_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:managed_error",
                Args::new([text("install gateway service")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let install_after_setup = world
            .look_up("hermes_cli.gateway_setup_service:install_after_setup")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("if_missing"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
            && !(world
                .is_true(
                    &world
                        .call(&install_after_setup, "__call__", Args::new([args_.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let force = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("force"), Val::Bool(false)]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_guard_named_profile_under_multiplexer",
            Args::default().with("force", force.clone()),
        )
        .await?;
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        let run_as_user = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("run_as_user"), Val::None]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_service_mgmt_blocked",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:_no_backend_exit",
                Args::new([text("install"), text("termux")]),
            )
            .await?;
        }
        let backend = call(
            world,
            "hermes_cli.gateway:_service_backend",
            Args::default(),
        )
        .await?;
        if equal(world, &backend, &text("systemd")).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:refuses_container_user_scope_install",
                        Args::new([system.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
            }
            call(
                world,
                "hermes_cli.gateway:_install_systemd_from_cli",
                Args::new([args_.clone()])
                    .with("force", force.clone())
                    .with("system", system.clone())
                    .with("run_as_user", run_as_user.clone()),
            )
            .await?;
        } else if equal(world, &backend, &text("launchd")).await? {
            call(
                world,
                "hermes_cli.gateway:launchd_install",
                Args::new([force.clone()])
                    .with(
                        "start_now",
                        Val::Bool(!matches!(
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("start_now"), Val::None])
                            )
                            .await?,
                            Val::Bool(false)
                        )),
                    )
                    .with(
                        "force_unit_path",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("force_unit_path"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .with(
                        "enable_on_startup",
                        Val::Bool(matches!(
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("start_on_login"), Val::None])
                            )
                            .await?,
                            Val::Bool(true)
                        )),
                    ),
            )
            .await?;
        } else if equal(world, &backend, &text("windows")).await? {
            world
                .call(
                    &call(world, "hermes_cli.gateway:_gw_windows", Args::default()).await?,
                    "install",
                    Args::default()
                        .with("force", force.clone())
                        .with(
                            "start_now",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("start_now"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "start_on_login",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("start_on_login"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "elevated_handoff",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    args_.clone(),
                                    text("elevated_handoff"),
                                    Val::Bool(false),
                                ]),
                            )
                            .await?,
                        ),
                )
                .await?;
        } else {
            call(
                world,
                "hermes_cli.gateway:_handle_no_backend",
                Args::new([text("install")])
                    .with("wsl", Val::Bool(true))
                    .with("s6", Val::Bool(true)),
            )
            .await?;
        }
        let record_installed_choice = world
            .look_up("hermes_cli.gateway_setup_service:record_installed_choice")
            .await?;
        world
            .call(
                &record_installed_choice,
                "__call__",
                Args::new([backend.clone(), args_.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_uninstall`
fn cmd_uninstall(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        call(
            world,
            "hermes_cli.gateway:_refuse_from_inside_gateway",
            Args::new([
                text("uninstall"),
                text("the gateway from terminating itself"),
            ]),
        )
        .await?;
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:managed_error",
                Args::new([text("uninstall gateway service")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_service_mgmt_blocked",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway:_no_backend_exit",
                Args::new([text("uninstall"), text("termux")]),
            )
            .await?;
        }
        let backend = call(
            world,
            "hermes_cli.gateway:_service_backend",
            Args::default(),
        )
        .await?;
        if !backend.is_none() {
            if matches!(
                call(
                    world,
                    "hermes_cli.gateway:_service_call",
                    Args::new([backend.clone(), text("uninstall"), system.clone()])
                )
                .await?,
                Val::Bool(false)
            ) {
                call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
            }
        } else {
            call(
                world,
                "hermes_cli.gateway:_handle_no_backend",
                Args::new([text("uninstall")])
                    .with("wsl", Val::Bool(false))
                    .with("s6", Val::Bool(true)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_host_multiplexer_for_all_verb`
fn host_multiplexer_for_all_verb(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let host_gateway = world.look_up("gateway.host_attach:host_gateway").await?;
            return Ok(Flow::Return(
                world
                    .call(&host_gateway, "__call__", Args::default())
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([text("Host gateway probe failed")])
                                .with("exc_info", error_2.clone()),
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

/// `hermes_cli.gateway:_host_multiplexer_is_ours`
fn host_multiplexer_is_ours(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let mut done_1 = block(async {
            let get_process_hermes_home = world
                .look_up("gateway.status:_get_process_hermes_home")
                .await?;
            let same_hermes_home = world.look_up("gateway.status:_same_hermes_home").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &same_hermes_home,
                            "__call__",
                            Args::new([
                                world.get(&owner, "home").await?,
                                world
                                    .call(&get_process_hermes_home, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.gateway:_print_unfolded_gateway_note`
fn print_unfolded_gateway_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let mut others = Val::None;
        let mut done_1 = block(async {
            others = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway:find_gateway_pids",
                        Args::default().with("all_profiles", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let pid = thing_4;
                    if !(!equal(world, &pid, &world.get(&owner, "pid").await?).await?) {
                        continue;
                    }
                    all_2.push(pid.clone());
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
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
        if !world.is_true(&others).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  ");
                shown_6 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([others.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" per-profile gateway process(es) still run beside it (PIDs: ");
                shown_6 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &others).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let p = thing_9;
                                    all_7.push(
                                        call(world, "builtins:str", Args::new([p.clone()])).await?,
                                    );
                                }
                                all_7
                            })]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(").");
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  They were left running; fold them in with: hermes gateway migrate --multiplex",
            )]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_start`
fn cmd_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let clear_host_for_all_start = world
            .look_up("hermes_cli.gateway_profile_lifecycle:clear_host_for_all_start")
            .await?;
        let host_needs_start = world
            .look_up("hermes_cli.gateway_profile_lifecycle:host_needs_start")
            .await?;
        let host_scope_for_all_verb = world
            .look_up("hermes_cli.gateway_profile_lifecycle:host_scope_for_all_verb")
            .await?;
        let profile_lifecycle = world
            .look_up("hermes_cli.gateway_profile_lifecycle:profile_lifecycle")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &profile_lifecycle,
                        "__call__",
                        Args::new([text("start"), args_.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        let start_all = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("all"), Val::Bool(false)]),
        )
        .await?;
        let force = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("force"), Val::Bool(false)]),
        )
        .await?;
        let mut owner = Val::None;
        let mut start_scope = Val::None;
        if world.is_true(&start_all).await? {
            owner = if world.is_true(&force).await? {
                Val::None
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_host_multiplexer_for_all_verb",
                    Args::default(),
                )
                .await?
            };
            if !owner.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&host_needs_start, "__call__", Args::new([owner.clone()]))
                            .await?,
                    )
                    .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("✓ The host gateway is already running — ");
                        shown_1 += &shown(
                            world,
                            &world.call(&owner, "describe", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "  One gateway per host serves every profile; nothing to start.",
                    )]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway:_print_unfolded_gateway_note",
                    Args::new([owner.clone()]),
                )
                .await?;
                return Ok(Val::None);
            }
            start_scope = world
                .call(
                    &host_scope_for_all_verb,
                    "__call__",
                    Args::new([owner.clone()]),
                )
                .await?;
        } else {
            call(
                world,
                "hermes_cli.gateway:_guard_named_profile_under_multiplexer",
                Args::default().with("force", force.clone()),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_dispatch_via_service_manager_if_s6",
                        Args::new([text("start")]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            start_scope = call(world, "contextlib:nullcontext", Args::default()).await?;
        }
        let scope_2 = start_scope.clone();
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if world.is_true(&start_all).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &clear_host_for_all_start,
                                "__call__",
                                Args::new([owner.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_service_mgmt_blocked",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.gateway:_no_backend_exit",
                    Args::new([text("start"), text("termux")]),
                )
                .await?;
            }
            let backend = call(
                world,
                "hermes_cli.gateway:_service_backend",
                Args::default(),
            )
            .await?;
            if !backend.is_none() {
                call(
                    world,
                    "hermes_cli.gateway:_service_call",
                    Args::new([backend.clone(), text("start"), system.clone()]),
                )
                .await?;
            } else {
                call(
                    world,
                    "hermes_cli.gateway:_handle_no_backend",
                    Args::new([text("start")])
                        .with("wsl", Val::Bool(true))
                        .with("s6", Val::Bool(false)),
                )
                .await?;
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

/// `hermes_cli.gateway:_cmd_stop`
fn cmd_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        call(
            world,
            "hermes_cli.gateway:_refuse_from_inside_gateway",
            Args::new([text("stop"), text("restart loops")]),
        )
        .await?;
        let host_scope_for_all_verb = world
            .look_up("hermes_cli.gateway_profile_lifecycle:host_scope_for_all_verb")
            .await?;
        let profile_lifecycle = world
            .look_up("hermes_cli.gateway_profile_lifecycle:profile_lifecycle")
            .await?;
        let report_profile_stop_failure = world
            .look_up("hermes_cli.gateway_profile_lifecycle:report_profile_stop_failure")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &profile_lifecycle,
                        "__call__",
                        Args::new([text("stop"), args_.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let stop_all = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("all"), Val::Bool(false)]),
        )
        .await?;
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        if !world.is_true(&stop_all).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:find_gateway_pids",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            && (world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_served_by_another_host_gateway",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?)
        {
            let owner = call(
                world,
                "hermes_cli.gateway:_served_by_another_host_gateway",
                Args::default(),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:print_error",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("The host gateway serves profile '");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:_current_profile_name",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("' — there is no separate gateway for this profile to stop.");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            if !owner.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("  ");
                        shown_2 += &shown(
                            world,
                            &world.call(&owner, "describe", Args::default()).await?,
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
                Args::new([text("  Stop or restart the host gateway instead:")]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            let owner_flag = if !owner.is_none() {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("-p ");
                    shown_3 +=
                        &shown(world, &world.get(&owner, "profile_label").await?, ' ', "").await?;
                    shown_3.push_str(" ");
                    Val::from(shown_3)
                }
            } else {
                text("")
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("    hermes ");
                    shown_4 += &shown(world, &owner_flag, ' ', "").await?;
                    shown_4.push_str("gateway stop      # takes every served profile offline");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("    hermes ");
                    shown_5 += &shown(world, &owner_flag, ' ', "").await?;
                    shown_5.push_str("gateway restart");
                    Val::from(shown_5)
                }]),
            )
            .await?;
            call(
                world,
                "sys:exit",
                Args::new([world
                    .look_up("hermes_cli.gateway:GATEWAY_FATAL_CONFIG_EXIT_CODE")
                    .await?]),
            )
            .await?;
        }
        let refuse_while_sessions_live = world
            .look_up("hermes_cli.gateway_lifecycle_guards:refuse_while_sessions_live")
            .await?;
        world
            .call(
                &refuse_while_sessions_live,
                "__call__",
                Args::new([text("stop"), args_.clone()]),
            )
            .await?;
        if world.is_true(&stop_all).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_dispatch_all_via_service_manager_if_s6",
                        Args::new([text("stop")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !world.is_true(&stop_all).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_dispatch_via_service_manager_if_s6",
                        Args::new([text("stop")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&stop_all).await? {
            let mut service_available = Val::None;
            let scope_6 = world
                .call(
                    &host_scope_for_all_verb,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway:_host_multiplexer_for_all_verb",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                service_available = call(
                    world,
                    "hermes_cli.gateway:_stop_installed_service",
                    Args::new([system.clone()]),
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
            let total = op(
                world,
                Op::Add,
                &call(
                    world,
                    "hermes_cli.gateway:kill_gateway_processes",
                    Args::default().with("all_profiles", Val::Bool(true)),
                )
                .await?,
                &if world.is_true(&service_available).await? {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
            if world.is_true(&total).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("✓ Stopped ");
                        shown_8 += &shown(world, &total, ' ', "").await?;
                        shown_8.push_str(" gateway process(es) across all profiles");
                        Val::from(shown_8)
                    }]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("✗ No gateway processes found")]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:_stop_installed_service",
                    Args::new([system.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("✓ Stopped ");
                    shown_9 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway:get_service_name",
                            Args::default(),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str(" service");
                    Val::from(shown_9)
                }]),
            )
            .await?;
        } else if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:stop_profile_gateway",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("✓ Stopped gateway for this profile")]),
            )
            .await?;
        } else {
            world
                .call(&report_profile_stop_failure, "__call__", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_stop_host_multiplexer`
fn stop_host_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let stopped = call(
            world,
            "hermes_cli.gateway:kill_gateway_processes",
            Args::default(),
        )
        .await?;
        if world.is_true(&stopped).await? {
            return Ok(stopped.clone());
        }
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:terminate_pid",
                Args::new([world.get(&owner, "pid").await?]).with("force", Val::Bool(false)),
            )
            .await?;
            return Ok(Flow::Return(Val::Int(1)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_restart_all`
fn restart_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let detach = locals.take("detach");
        let restart_all_verb_scope = world
            .look_up("hermes_cli.gateway_profile_lifecycle:restart_all_verb_scope")
            .await?;
        let owner = call(
            world,
            "hermes_cli.gateway:_host_multiplexer_for_all_verb",
            Args::default(),
        )
        .await?;
        if !owner.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_host_multiplexer_is_ours",
                        Args::new([owner.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            call(
                world,
                "hermes_cli.gateway:print_error",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("The host gateway runs under profile '");
                    shown_1 +=
                        &shown(world, &world.get(&owner, "profile_label").await?, ' ', "").await?;
                    shown_1.push_str("'.");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("  ");
                    shown_2 += &shown(
                        world,
                        &world.call(&owner, "describe", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
            call(world, "builtins:print", Args::new([text("  `--all` restarts the one host multiplexer, and this profile is not its owner.")])).await?;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("    hermes -p ");
                    shown_3 +=
                        &shown(world, &world.get(&owner, "profile_label").await?, ' ', "").await?;
                    shown_3.push_str(" gateway restart --all");
                    Val::from(shown_3)
                }]),
            )
            .await?;
            call(
                world,
                "sys:exit",
                Args::new([world
                    .look_up("hermes_cli.gateway:GATEWAY_FATAL_CONFIG_EXIT_CODE")
                    .await?]),
            )
            .await?;
        }
        let scope_4 = world
            .call(
                &restart_all_verb_scope,
                "__call__",
                Args::new([owner.clone()]),
            )
            .await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
            let owe_online_notice = entered_6;
            call(
                world,
                "hermes_cli.gateway:_restart_all_as_host",
                Args::new([
                    owner.clone(),
                    system.clone(),
                    detach.clone(),
                    owe_online_notice.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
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

/// `hermes_cli.gateway:_restart_all_as_host`
fn restart_all_as_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let system = locals.take("system");
        let detach = locals.take("detach");
        let owe_online_notice = locals.take("owe_online_notice");
        let service_stopped = call(
            world,
            "hermes_cli.gateway:_stop_installed_service",
            Args::new([system.clone()]),
        )
        .await?;
        if !owner.is_none() {
            let stopped = call(
                world,
                "hermes_cli.gateway:_stop_host_multiplexer",
                Args::new([owner.clone()]),
            )
            .await?;
            let total = op(
                world,
                Op::Add,
                &stopped,
                &if world.is_true(&service_stopped).await? {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
            if world.is_true(&total).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("✓ Stopped the host gateway (PID ");
                        shown_1 += &shown(world, &world.get(&owner, "pid").await?, ' ', "").await?;
                        shown_1.push_str("; serves ");
                        shown_1 += &shown(
                            world,
                            &{
                                let first_2 = world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([world.get(&owner, "profiles").await?]),
                                    )
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("unknown")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.gateway:_print_unfolded_gateway_note",
                Args::new([owner.clone()]),
            )
            .await?;
        } else {
            let total = op(
                world,
                Op::Add,
                &call(
                    world,
                    "hermes_cli.gateway:kill_gateway_processes",
                    Args::default().with("all_profiles", Val::Bool(true)),
                )
                .await?,
                &if world.is_true(&service_stopped).await? {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
            if world.is_true(&total).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("✓ Stopped ");
                        shown_3 += &shown(world, &total, ' ', "").await?;
                        shown_3.push_str(" gateway process(es) across all profiles");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            }
        }
        call(
            world,
            "hermes_cli.gateway:_wait_for_gateway_exit",
            Args::default()
                .with("timeout", Val::Float(10.0))
                .with("force_after", Val::Float(5.0)),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_wait_for_api_server_port_free",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_discard_dead_host_record",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_forget_host_gateway_probe",
            Args::default(),
        )
        .await?;
        world
            .call(&owe_online_notice, "__call__", Args::default())
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([text("Starting gateway...")]),
        )
        .await?;
        let kind = call(
            world,
            "hermes_cli.gateway:_installed_service_kind_for",
            Args::new([world.look_up("hermes_cli.gateway:is_windows").await?]),
        )
        .await?;
        if !kind.is_none() {
            call(
                world,
                "hermes_cli.gateway:_service_call",
                Args::new([kind.clone(), text("start"), system.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let get_routing_process_hermes_home = world
            .look_up("hermes_constants:get_routing_process_hermes_home")
            .await?;
        let named_profile_home = world.look_up("hermes_constants:named_profile_home").await?;
        if world.is_true(&detach).await?
            || (!world
                .call(
                    &named_profile_home,
                    "__call__",
                    Args::new([world
                        .call(
                            &get_routing_process_hermes_home,
                            "__call__",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
                .is_none())
        {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_spawn_detached_gateway",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            {
                call(
                    world,
                    "hermes_cli.gateway:print_error",
                    Args::new([text(
                        "Failed to start the host gateway as a background process.",
                    )]),
                )
                .await?;
                call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
            }
            call(
                world,
                "builtins:print",
                Args::new([text("✓ Started the host gateway as a background process")]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:run_gateway",
            Args::default()
                .with("verbose", Val::Int(0))
                .with("replace", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:<lambda>:5203`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.gateway:_cmd_restart`
fn cmd_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        call(
            world,
            "hermes_cli.gateway:_refuse_from_inside_gateway",
            Args::new([text("restart"), text("restart loops")]),
        )
        .await?;
        let profile_lifecycle = world
            .look_up("hermes_cli.gateway_profile_lifecycle:profile_lifecycle")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &profile_lifecycle,
                        "__call__",
                        Args::new([text("restart"), args_.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        let restart_all = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("all"), Val::Bool(false)]),
        )
        .await?;
        let force = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("force"), Val::Bool(false)]),
        )
        .await?;
        if !world.is_true(&restart_all).await? {
            call(
                world,
                "hermes_cli.gateway:_guard_named_profile_under_multiplexer",
                Args::default().with("force", force.clone()),
            )
            .await?;
        }
        let refuse_while_sessions_live = world
            .look_up("hermes_cli.gateway_lifecycle_guards:refuse_while_sessions_live")
            .await?;
        world
            .call(
                &refuse_while_sessions_live,
                "__call__",
                Args::new([text("restart"), args_.clone()]),
            )
            .await?;
        if world.is_true(&restart_all).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_dispatch_all_via_service_manager_if_s6",
                        Args::new([text("restart")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !world.is_true(&restart_all).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:_dispatch_via_service_manager_if_s6",
                        Args::new([text("restart")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&restart_all).await? {
            call(
                world,
                "hermes_cli.gateway:_restart_all",
                Args::new([
                    system.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("detach"), Val::Bool(false)]),
                    )
                    .await?,
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway:_reap_unsupervised_gateway_orphans",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gateway:logger").await?,
                            "debug",
                            Args::new([
                                text("orphan reap before gateway restart failed: %s"),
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
        let kind = call(
            world,
            "hermes_cli.gateway:_installed_service_kind_for",
            Args::new([world.look_up("hermes_cli.gateway:is_windows").await?]),
        )
        .await?;
        let service_configured = {
            let first_4 = Val::Bool(!kind.is_none());
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(!equal(world, &kind, &text("windows")).await?);
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world
                            .call(
                                &call(world, "hermes_cli.gateway:_gw_windows", Args::default())
                                    .await?,
                                "is_installed",
                                Args::default(),
                            )
                            .await?
                    }
                }
            } else {
                first_4
            }
        };
        if !kind.is_none() {
            let swallow = if equal(world, &kind, &text("windows")).await? {
                Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ])
            } else {
                Val::tuple([])
            };
            let mut done_5 = block(async {
                call(
                    world,
                    "hermes_cli.gateway:_service_call",
                    Args::new([kind.clone(), text("restart"), system.clone()]),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple({
                        let mut all_7 = Vec::new();
                        all_7.push(world.look_up("subprocess:CalledProcessError").await?);
                        all_7.extend(world.items(&swallow).await?);
                        all_7
                    }),
                )
                .await?
                {
                    done_5 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if (equal(world, &kind, &text("systemd")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:supports_systemd_services",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway:get_systemd_linger_status",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            let linger_ok = part_8;
            let _detail = part_9;
            if !matches!(linger_ok.clone(), Val::Bool(true)) {
                let getpass = world.look_up("getpass").await?;
                call(world, "hermes_cli.gateway:_print_lines", Args::new([text(""), text("⚠ Cannot restart gateway as a service — linger is not enabled."), text("  The gateway user service requires linger to function on headless servers."), text(""), { let mut shown_10 = String::new();
shown_10.push_str("  Run:  sudo loginctl enable-linger ");
shown_10 += &shown(world, &world.call(&getpass, "getuser", Args::default()).await?, ' ', "").await?;
Val::from(shown_10) }, text(""), text("  Then restart the gateway:"), text("    hermes gateway restart")])).await?;
                return Ok(Val::None);
            }
        }
        if world.is_true(&service_configured).await? {
            call(world, "hermes_cli.gateway:_print_lines", Args::new([text(""), text("✗ Gateway service restart failed."), text("  The service definition exists, but the service manager did not recover it."), text("  Fix the service, then retry: hermes gateway start")])).await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
        let gateway_declares_external_supervisor = world
            .look_up("hermes_cli.gateway_supervised_restart:gateway_declares_external_supervisor")
            .await?;
        let refuse_restart_of_service_managed_gateway = world
            .look_up(
                "hermes_cli.gateway_supervised_restart:refuse_restart_of_service_managed_gateway",
            )
            .await?;
        let restart_externally_supervised_gateway = world
            .look_up("hermes_cli.gateway_supervised_restart:restart_externally_supervised_gateway")
            .await?;
        let start_restart_replacement = world
            .look_up("hermes_cli.gateway_supervised_restart:start_restart_replacement")
            .await?;
        let supervised_pid = world
            .call(&get_running_pid, "__call__", Args::default())
            .await?;
        if world.is_true(&supervised_pid).await?
            && world
                .is_true(
                    &world
                        .call(
                            &gateway_declares_external_supervisor,
                            "__call__",
                            Args::new([supervised_pid.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &restart_externally_supervised_gateway,
                    "__call__",
                    Args::new([supervised_pid.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &refuse_restart_of_service_managed_gateway,
                "__call__",
                Args::new([supervised_pid.clone()]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:stop_profile_gateway",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("✓ Stopped gateway for this profile")]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway:_wait_for_gateway_exit",
            Args::default()
                .with("timeout", Val::Float(10.0))
                .with("force_after", Val::Float(5.0)),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_wait_for_api_server_port_free",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway:_forget_host_gateway_probe",
            Args::default(),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text("Starting gateway...")]),
        )
        .await?;
        world
            .call(
                &start_restart_replacement,
                "__call__",
                Args::new([args_.clone()]).with("force", force.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_status_host_kind`
fn status_host_kind(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_termux", Args::default()).await?)
            .await?
        {
            return Ok(text("termux"));
        }
        if world
            .is_true(&call(world, "hermes_cli.gateway:is_wsl", Args::default()).await?)
            .await?
        {
            return Ok(text("wsl"));
        }
        Ok(
            if world
                .is_true(&call(world, "hermes_cli.gateway:is_windows", Args::default()).await?)
                .await?
            {
                text("windows")
            } else {
                text("other")
            },
        )
    })
}

/// `hermes_cli.gateway:_cmd_status`
fn cmd_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let print_parked_status = world
            .look_up("hermes_cli.gateway_profile_lifecycle:print_parked_status")
            .await?;
        let print_standalone_by_config = world
            .look_up("hermes_cli.gateway_status_notes:print_standalone_by_config")
            .await?;
        let report_incompatible_owner = world
            .look_up("hermes_cli.gateway_status_notes:report_incompatible_owner")
            .await?;
        let deep = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("deep"), Val::Bool(false)]),
        )
        .await?;
        let full = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("full"), Val::Bool(false)]),
        )
        .await?;
        let system = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
        )
        .await?;
        let snapshot = call(
            world,
            "hermes_cli.gateway:get_gateway_runtime_snapshot",
            Args::default().with("system", system.clone()),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&print_parked_status, "__call__", Args::default())
                    .await?,
            )
            .await?
            && !(world
                .is_true(&world.get(&snapshot, "running").await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let profile_is_standalone = world
            .look_up("hermes_cli.profiles:profile_is_standalone")
            .await?;
        let active_standalone = {
            let first_1 = Val::Bool(
                !equal(
                    world,
                    &{
                        let first_2 = world
                            .call(&get_active_profile_name, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("default")
                        }
                    },
                    &text("default"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &profile_is_standalone,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway:get_hermes_home",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?
            } else {
                first_1
            }
        };
        if world.is_true(&active_standalone).await? {
            let standalone_deprecation_notice = world
                .look_up("hermes_cli.gateway_multiplex_mode:STANDALONE_DEPRECATION_NOTICE")
                .await?;
            call(world, "builtins:print", Args::new([text("standalone by config (gateway.standalone: true) — temporary compatibility shim")])).await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  ");
                    shown_3 += &shown(world, &standalone_deprecation_notice, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        let windows_service_installed = Shared::of({
            let first_4 = call(world, "hermes_cli.gateway:is_windows", Args::default()).await?;
            if world.is_true(&first_4).await? {
                world
                    .call(
                        &call(world, "hermes_cli.gateway:_gw_windows", Args::default()).await?,
                        "is_installed",
                        Args::default(),
                    )
                    .await?
            } else {
                first_4
            }
        });
        if !world.is_true(&active_standalone).await?
            && !(world
                .is_true(&world.get(&snapshot, "running").await?)
                .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "✓ Gateway is running via the default-profile multiplexer",
                )]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Manage it from the default profile: hermes gateway status",
                )]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_print_served_ingress_urls",
                Args::new([world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_print_unserved_shared_ingress",
                Args::new([world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        } else {
            let mut kind = Val::None;
            if !{
                kind = call(
                    world,
                    "hermes_cli.gateway:_installed_service_kind_for",
                    Args::new([world.closure(
                        "hermes_cli.gateway:_cmd_status.<locals>.<lambda>",
                        &[],
                        cmd_status_lambda_2,
                        vec![],
                        &[("_windows_service_installed", &windows_service_installed)],
                    )]),
                )
                .await?;
                kind.clone()
            }
            .is_none()
            {
                if equal(world, &kind, &text("systemd")).await? {
                    call(
                        world,
                        "hermes_cli.gateway:systemd_status",
                        Args::new([deep.clone()])
                            .with("system", system.clone())
                            .with("full", full.clone()),
                    )
                    .await?;
                } else if equal(world, &kind, &text("launchd")).await? {
                    call(
                        world,
                        "hermes_cli.gateway:launchd_status",
                        Args::new([deep.clone()]),
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &call(world, "hermes_cli.gateway:_gw_windows", Args::default()).await?,
                            "status",
                            Args::default().with("deep", deep.clone()),
                        )
                        .await?;
                }
                call(
                    world,
                    "hermes_cli.gateway:_print_gateway_process_mismatch",
                    Args::new([snapshot.clone()]),
                )
                .await?;
                world
                    .call(
                        &report_incompatible_owner,
                        "__call__",
                        Args::new([Val::tuple([])]),
                    )
                    .await?;
                call(
                    world,
                    "hermes_cli.gateway:_print_multiplex_standalone_reason",
                    Args::default(),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway:_print_served_ingress_urls",
                    Args::default(),
                )
                .await?;
            } else {
                let pids = call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&snapshot, "gateway_pids").await?]),
                )
                .await?;
                if world.is_true(&pids).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &report_incompatible_owner,
                                    "__call__",
                                    Args::new([pids.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                } else if world.is_true(&pids).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("✓ Gateway is running (PID: ");
                            shown_5 += &shown(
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
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("  (Running manually, not as a system service)")]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_runtime_health",
                        Args::default(),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_multiplex_standalone_reason",
                        Args::default(),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_served_ingress_urls",
                        Args::default(),
                    )
                    .await?;
                    call(world, "builtins:print", Args::default()).await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_lines",
                        Args::default()
                            .all(
                                &item(
                                    world,
                                    &world
                                        .look_up("hermes_cli.gateway:_STATUS_RUNNING_HINTS")
                                        .await?,
                                    &call(
                                        world,
                                        "hermes_cli.gateway:_status_host_kind",
                                        Args::default(),
                                    )
                                    .await?,
                                )
                                .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?;
                } else if world
                    .is_true(&world.get(&snapshot, "service_running").await?)
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("✓ Gateway is running (supervised by ");
                            shown_6 +=
                                &shown(world, &world.get(&snapshot, "manager").await?, ' ', "")
                                    .await?;
                            shown_6.push_str(")");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_runtime_health",
                        Args::default(),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_multiplex_standalone_reason",
                        Args::default(),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_served_ingress_urls",
                        Args::default(),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("✗ Gateway is not running")]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_runtime_health",
                        Args::default(),
                    )
                    .await?;
                    call(world, "builtins:print", Args::default()).await?;
                    call(world, "builtins:print", Args::new([text("To start:")])).await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("  hermes gateway run      # Run in foreground")]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli.gateway:_print_lines",
                        Args::default()
                            .all(
                                &item(
                                    world,
                                    &world
                                        .look_up("hermes_cli.gateway:_STATUS_STOPPED_HINTS")
                                        .await?,
                                    &call(
                                        world,
                                        "hermes_cli.gateway:_status_host_kind",
                                        Args::default(),
                                    )
                                    .await?,
                                )
                                .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?;
                }
            }
        }
        let mut user = Val::None;
        if world
            .is_true(&{
                user = world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway:gateway_service_owner")
                            .await?,
                        "adopted_foreign_service_account",
                        Args::default(),
                    )
                    .await?;
                user.clone()
            })
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str(
                        "\nProfile config checks skipped: run `hermes gateway status` as ",
                    );
                    shown_7 += &shown(world, &user, ' ', "").await?;
                    shown_7.push_str(" for them.");
                    Val::from(shown_7)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "hermes_cli.gateway:_print_duplicate_credential_warnings",
                Args::default(),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway:_print_other_profiles_gateway_status",
                Args::default(),
            )
            .await?;
            world
                .call(&print_standalone_by_config, "__call__", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_status.<locals>.<lambda>`
fn cmd_status_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let windows_service_installed = locals.shared("_windows_service_installed");
        Ok(windows_service_installed.get())
    })
}

/// `hermes_cli.gateway:_cmd_list`
fn cmd_list(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "hermes_cli.gateway:_gateway_list", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_migrate_legacy`
fn cmd_migrate_legacy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let dry_run = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("dry_run"), Val::Bool(false)]),
        )
        .await?;
        let yes = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("yes"), Val::Bool(false)]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway:supports_systemd_services",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            && !(world
                .is_true(&call(world, "hermes_cli.gateway:is_macos", Args::default()).await?)
                .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Legacy unit migration only applies to systemd-based Linux hosts.",
                )]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.gateway:remove_legacy_hermes_units",
            Args::default()
                .with("interactive", Val::Bool(!world.is_true(&yes).await?))
                .with("dry_run", dry_run.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_cmd_migrate`
fn cmd_migrate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cmd_migrate = world
            .look_up("hermes_cli.gateway_migrate:cmd_migrate")
            .await?;
        world
            .call(&cmd_migrate, "__call__", Args::new([args_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway:_gateway_command_inner`
fn gateway_command_inner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.gateway:_GATEWAY_SUBCOMMANDS")
                    .await?,
                "get",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("gateway_command"), Val::None]),
                )
                .await?]),
            )
            .await?;
        if !handler.is_none() {
            world
                .call(&handler, "__call__", Args::new([args_.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway:GatewayRuntimeSnapshot.running",
        gateway_runtime_snapshot_running
    ),
    code!(
        "hermes_cli.gateway:GatewayRuntimeSnapshot.has_process_service_mismatch",
        gateway_runtime_snapshot_has_process_service_mismatch
    ),
    code!("hermes_cli.gateway:_get_service_pids", get_service_pids),
    code!("hermes_cli.gateway:_get_parent_pid", get_parent_pid),
    code!(
        "hermes_cli.gateway:_is_pid_ancestor_of_current_process",
        is_pid_ancestor_of_current_process
    ),
    code!(
        "hermes_cli.gateway:_request_gateway_self_restart",
        request_gateway_self_restart
    ),
    code!(
        "hermes_cli.gateway:_graceful_restart_via_sigusr1",
        graceful_restart_via_sigusr1
    ),
    code!("hermes_cli.gateway:_wait_for_pid_exit", wait_for_pid_exit),
    code!(
        "hermes_cli.gateway:_probe_loop_tick_socket",
        probe_loop_tick_socket
    ),
    code!(
        "hermes_cli.gateway:_ping_loop_tick_witness",
        ping_loop_tick_witness
    ),
    code!(
        "hermes_cli.gateway:_probe_loop_tick_tcp",
        probe_loop_tick_tcp
    ),
    code!(
        "hermes_cli.gateway:_probe_loop_tick_socket_sustained",
        probe_loop_tick_socket_sustained
    ),
    code!(
        "hermes_cli.gateway:probe_gateway_loop_liveness",
        probe_gateway_loop_liveness
    ),
    code!(
        "hermes_cli.gateway:_escalate_wedged_gateway",
        escalate_wedged_gateway
    ),
    code!("hermes_cli.gateway:_get_ancestor_pids", get_ancestor_pids),
    code!("hermes_cli.gateway:_append_unique_pid", append_unique_pid),
    code!("hermes_cli.gateway:_iter_proc_cmdlines", iter_proc_cmdlines),
    code!("hermes_cli.gateway:_scan_gateway_pids", scan_gateway_pids),
    code!("hermes_cli.gateway:_parse_ps_line", parse_ps_line),
    code!(
        "hermes_cli.gateway:_iter_windows_list_processes",
        iter_windows_list_processes
    ),
    code!(
        "hermes_cli.gateway:_windows_process_listing",
        windows_process_listing
    ),
    code!(
        "hermes_cli.gateway:_filter_venv_launcher_stubs",
        filter_venv_launcher_stubs
    ),
    code!("hermes_cli.gateway:find_gateway_pids", find_gateway_pids),
    code!(
        "hermes_cli.gateway:find_profile_gateway_processes",
        find_profile_gateway_processes
    ),
    code!("hermes_cli.gateway:_scm_service_field", scm_service_field),
    code!(
        "hermes_cli.gateway:find_windows_gateway_services",
        find_windows_gateway_services
    ),
    code!(
        "hermes_cli.gateway:_gateway_run_args_for_profile",
        gateway_run_args_for_profile
    ),
    code!("hermes_cli.gateway:_extract_listen_arg", extract_listen_arg),
    code!(
        "hermes_cli.gateway:_capture_gateway_argv",
        capture_gateway_argv
    ),
    code!(
        "hermes_cli.gateway:_prepare_profile_gateway_update_restart",
        prepare_profile_gateway_update_restart
    ),
    code!(
        "hermes_cli.gateway:launch_detached_gateway_restart_by_cmdline",
        launch_detached_gateway_restart_by_cmdline
    ),
    code!(
        "hermes_cli.gateway:launch_detached_profile_gateway_restart",
        launch_detached_profile_gateway_restart
    ),
    code!(
        "hermes_cli.gateway:_spawn_gateway_restart_watcher",
        spawn_gateway_restart_watcher
    ),
    code!(
        "hermes_cli.gateway:_systemd_unit_is_active",
        systemd_unit_is_active
    ),
    code!(
        "hermes_cli.gateway:_probe_systemd_service_running",
        probe_systemd_service_running
    ),
    code!("hermes_cli.gateway:_parse_kv_pairs", parse_kv_pairs),
    code!("hermes_cli.gateway:_systemctl_show", systemctl_show),
    code!(
        "hermes_cli.gateway:_unit_environment_value",
        unit_environment_value
    ),
    code!(
        "hermes_cli.gateway:_hermes_home_pinned_by_unit",
        hermes_home_pinned_by_unit
    ),
    code!(
        "hermes_cli.gateway:_hermes_home_from_systemd_unit_file",
        hermes_home_from_systemd_unit_file
    ),
    code!(
        "hermes_cli.gateway:_sync_hermes_home_from_systemd_unit",
        sync_hermes_home_from_systemd_unit
    ),
    code!(
        "hermes_cli.gateway:_read_systemd_unit_properties",
        read_systemd_unit_properties
    ),
    code!("hermes_cli.gateway:_positive_pid", positive_pid),
    code!(
        "hermes_cli.gateway:_systemd_main_pid_from_props",
        systemd_main_pid_from_props
    ),
    code!("hermes_cli.gateway:_runtime_state_pid", runtime_state_pid),
    code!("hermes_cli.gateway:_systemd_main_pid", systemd_main_pid),
    code!(
        "hermes_cli.gateway:_read_gateway_runtime_status",
        read_gateway_runtime_status
    ),
    code!("hermes_cli.gateway:_systemd_cli_bits", systemd_cli_bits),
    code!(
        "hermes_cli.gateway:_wait_for_systemd_service_restart",
        wait_for_systemd_service_restart
    ),
    code!(
        "hermes_cli.gateway:_systemd_restart_wait_timeout",
        systemd_restart_wait_timeout
    ),
    code!(
        "hermes_cli.gateway:_systemd_unit_is_start_limited",
        systemd_unit_is_start_limited
    ),
    code!(
        "hermes_cli.gateway:_systemd_error_indicates_start_limit",
        systemd_error_indicates_start_limit
    ),
    code!(
        "hermes_cli.gateway:_systemd_service_is_start_limited",
        systemd_service_is_start_limited
    ),
    code!(
        "hermes_cli.gateway:_print_systemd_start_limit_wait",
        print_systemd_start_limit_wait
    ),
    code!(
        "hermes_cli.gateway:_recover_pending_systemd_restart",
        recover_pending_systemd_restart
    ),
    code!(
        "hermes_cli.gateway:_parse_launchd_pid_from_list_output",
        parse_launchd_pid_from_list_output
    ),
    code!(
        "hermes_cli.gateway:_parse_launchd_pid_from_print_output",
        parse_launchd_pid_from_print_output
    ),
    code!(
        "hermes_cli.gateway:_launchd_print_service_pid",
        launchd_print_service_pid
    ),
    code!(
        "hermes_cli.gateway:_launchd_service_registered",
        launchd_service_registered
    ),
    code!(
        "hermes_cli.gateway:_locate_launchd_gateway_service",
        locate_launchd_gateway_service
    ),
    code!(
        "hermes_cli.gateway:_probe_launchd_service_running",
        probe_launchd_service_running
    ),
    code!(
        "hermes_cli.gateway:_s6_gateway_snapshot",
        s6_gateway_snapshot
    ),
    code!(
        "hermes_cli.gateway:get_gateway_runtime_snapshot",
        get_gateway_runtime_snapshot
    ),
    code!(
        "hermes_cli.gateway:_format_gateway_pids",
        format_gateway_pids
    ),
    code!(
        "hermes_cli.gateway:_print_gateway_process_mismatch",
        print_gateway_process_mismatch
    ),
    code!(
        "hermes_cli.gateway:_print_multiplex_standalone_reason",
        print_multiplex_standalone_reason
    ),
    code!(
        "hermes_cli.gateway:_print_served_ingress_urls",
        print_served_ingress_urls
    ),
    code!(
        "hermes_cli.gateway:_print_unserved_shared_ingress",
        print_unserved_shared_ingress
    ),
    code!(
        "hermes_cli.gateway:_print_other_profiles_gateway_status",
        print_other_profiles_gateway_status
    ),
    code!(
        "hermes_cli.gateway:_print_duplicate_credential_warnings",
        print_duplicate_credential_warnings
    ),
    code!("hermes_cli.gateway:_gateway_list", gateway_list),
    code!(
        "hermes_cli.gateway:kill_gateway_processes",
        kill_gateway_processes
    ),
    code!(
        "hermes_cli.gateway:_reaper_candidate_is_supervisor_owned",
        reaper_candidate_is_supervisor_owned
    ),
    code!(
        "hermes_cli.gateway:_reap_unsupervised_gateway_orphans",
        reap_unsupervised_gateway_orphans
    ),
    code!(
        "hermes_cli.gateway:_reaper_exclusion_pids",
        reaper_exclusion_pids
    ),
    code!("hermes_cli.gateway:_await_gateway_exit", await_gateway_exit),
    code!(
        "hermes_cli.gateway:_force_kill_survivors",
        force_kill_survivors
    ),
    code!(
        "hermes_cli.gateway:stop_profile_gateway",
        stop_profile_gateway
    ),
    code!("hermes_cli.gateway:is_linux", is_linux),
    code!(
        "hermes_cli.gateway:_wsl_systemd_operational",
        wsl_systemd_operational
    ),
    code!(
        "hermes_cli.gateway:_systemd_operational",
        systemd_operational
    ),
    code!(
        "hermes_cli.gateway:supports_systemd_services",
        supports_systemd_services
    ),
    code!("hermes_cli.gateway:is_macos", is_macos),
    code!("hermes_cli.gateway:is_windows", is_windows),
    code!("hermes_cli.gateway:_gw_windows", gw_windows),
    code!(
        "hermes_cli.gateway:_windows_scheduled_task_state",
        windows_scheduled_task_state
    ),
    code!(
        "hermes_cli.gateway:_windows_scheduled_task_supervises",
        windows_scheduled_task_supervises
    ),
    code!(
        "hermes_cli.gateway:_gateway_detached_env",
        gateway_detached_env
    ),
    code!("hermes_cli.gateway:_stdin_is_tty", stdin_is_tty),
    code!(
        "hermes_cli.gateway:_windows_gateway_should_absorb_console_controls",
        windows_gateway_should_absorb_console_controls
    ),
    code!(
        "hermes_cli.gateway:_windows_console_window_attached",
        windows_console_window_attached
    ),
    code!(
        "hermes_cli.gateway:_windows_gateway_breakaway_state",
        windows_gateway_breakaway_state
    ),
    code!(
        "hermes_cli.gateway:_profile_name_from_home",
        profile_name_from_home
    ),
    code!(
        "hermes_cli.gateway:_native_service_homes",
        native_service_homes
    ),
    code!(
        "hermes_cli.gateway:_bare_unit_pinned_home",
        bare_unit_pinned_home
    ),
    code!(
        "hermes_cli.gateway:_home_owns_bare_service_name",
        home_owns_bare_service_name
    ),
    code!("hermes_cli.gateway:_profile_suffix", profile_suffix),
    code!(
        "hermes_cli.gateway:_current_profile_name",
        current_profile_name
    ),
    code!("hermes_cli.gateway:_profile_arg", profile_arg),
    code!("hermes_cli.gateway:get_service_name", get_service_name),
    code!(
        "hermes_cli.gateway:user_systemd_unit_dir",
        user_systemd_unit_dir
    ),
    code!(
        "hermes_cli.gateway:get_systemd_unit_path",
        get_systemd_unit_path
    ),
    code!(
        "hermes_cli.gateway:SystemScopeRequiresRootError.__str__",
        system_scope_requires_root_error_str
    ),
    code!("hermes_cli.gateway:_user_runtime_dir", user_runtime_dir),
    code!(
        "hermes_cli.gateway:_user_dbus_socket_path",
        user_dbus_socket_path
    ),
    code!(
        "hermes_cli.gateway:_user_systemd_private_socket_path",
        user_systemd_private_socket_path
    ),
    code!("hermes_cli.gateway:_path_exists_safe", path_exists_safe),
    code!(
        "hermes_cli.gateway:_runtime_dir_is_ours",
        runtime_dir_is_ours
    ),
    code!(
        "hermes_cli.gateway:_user_systemd_socket_ready",
        user_systemd_socket_ready
    ),
    code!(
        "hermes_cli.gateway:_ensure_user_systemd_env",
        ensure_user_systemd_env
    ),
    code!(
        "hermes_cli.gateway:_wait_for_user_dbus_socket",
        wait_for_user_dbus_socket
    ),
    code!(
        "hermes_cli.gateway:_wait_for_target_user_bus",
        wait_for_target_user_bus
    ),
    code!(
        "hermes_cli.gateway:_loginctl_enable_linger",
        loginctl_enable_linger
    ),
    code!(
        "hermes_cli.gateway:_completed_process_detail",
        completed_process_detail
    ),
    code!(
        "hermes_cli.gateway:_preflight_user_systemd",
        preflight_user_systemd
    ),
    code!(
        "hermes_cli.gateway:_raise_user_systemd_unavailable",
        raise_user_systemd_unavailable
    ),
    code!("hermes_cli.gateway:_systemctl_cmd", systemctl_cmd),
    code!("hermes_cli.gateway:_run_systemctl", run_systemctl),
    code!(
        "hermes_cli.gateway:_service_scope_label",
        service_scope_label
    ),
    code!(
        "hermes_cli.gateway:get_installed_systemd_scopes",
        get_installed_systemd_scopes
    ),
    code!(
        "hermes_cli.gateway:has_conflicting_systemd_units",
        has_conflicting_systemd_units
    ),
    code!(
        "hermes_cli.gateway:_legacy_unit_search_paths",
        legacy_unit_search_paths
    ),
    code!(
        "hermes_cli.gateway:_find_legacy_hermes_units",
        find_legacy_hermes_units
    ),
    code!(
        "hermes_cli.gateway:has_legacy_hermes_units",
        has_legacy_hermes_units
    ),
    code!(
        "hermes_cli.gateway:print_legacy_unit_warning",
        print_legacy_unit_warning
    ),
    code!(
        "hermes_cli.gateway:remove_legacy_hermes_units",
        remove_legacy_hermes_units
    ),
    code!(
        "hermes_cli.gateway:print_systemd_scope_conflict_warning",
        print_systemd_scope_conflict_warning
    ),
    code!(
        "hermes_cli.gateway:refuses_container_user_scope_install",
        refuses_container_user_scope_install
    ),
    code!(
        "hermes_cli.gateway:_require_root_for_system_service",
        require_root_for_system_service
    ),
    code!(
        "hermes_cli.gateway:_system_service_identity",
        system_service_identity
    ),
    code!(
        "hermes_cli.gateway:_read_systemd_user_from_unit",
        read_systemd_user_from_unit
    ),
    code!(
        "hermes_cli.gateway:_default_system_service_user",
        default_system_service_user
    ),
    code!(
        "hermes_cli.gateway:prompt_linux_gateway_install_scope",
        prompt_linux_gateway_install_scope
    ),
    code!(
        "hermes_cli.gateway:install_linux_gateway_from_setup",
        install_linux_gateway_from_setup
    ),
    code!(
        "hermes_cli.gateway:get_systemd_linger_status",
        get_systemd_linger_status
    ),
    code!(
        "hermes_cli.gateway:get_launchd_plist_path",
        get_launchd_plist_path
    ),
    code!(
        "hermes_cli.gateway:launchd_gateway_labels_for_install",
        launchd_gateway_labels_for_install
    ),
    code!(
        "hermes_cli.gateway:legacy_launchd_labels_for_install",
        legacy_launchd_labels_for_install
    ),
    code!("hermes_cli.gateway:get_python_path", get_python_path),
    code!(
        "hermes_cli.gateway:_build_user_local_paths",
        build_user_local_paths
    ),
    code!(
        "hermes_cli.gateway:_build_wsl_interop_paths",
        build_wsl_interop_paths
    ),
    code!(
        "hermes_cli.gateway:_remap_path_for_user",
        remap_path_for_user
    ),
    code!(
        "hermes_cli.gateway:_installed_unit_ld_library_path",
        installed_unit_ld_library_path
    ),
    code!(
        "hermes_cli.gateway:_ld_library_path_line",
        ld_library_path_line
    ),
    code!(
        "hermes_cli.gateway:_hermes_home_for_target_user",
        hermes_home_for_target_user
    ),
    code!(
        "hermes_cli.gateway:_build_service_path_dirs",
        build_service_path_dirs
    ),
    code!(
        "hermes_cli.gateway:_stable_service_working_dir",
        stable_service_working_dir
    ),
    code!(
        "hermes_cli.gateway:_systemd_watchdog_seconds",
        systemd_watchdog_seconds
    ),
    code!(
        "hermes_cli.gateway:_pm_managed_node_dirs",
        pm_managed_node_dirs
    ),
    code!(
        "hermes_cli.gateway:_append_node_dir_for_service",
        append_node_dir_for_service
    ),
    code!("hermes_cli.gateway:_systemd_command", systemd_command),
    code!(
        "hermes_cli.gateway:_prepare_service_launcher",
        prepare_service_launcher
    ),
    code!(
        "hermes_cli.gateway:generate_systemd_unit",
        generate_systemd_unit
    ),
    code!(
        "hermes_cli.gateway:_normalize_service_definition",
        normalize_service_definition
    ),
    code!(
        "hermes_cli.gateway:_strip_optional_systemd_directives",
        strip_optional_systemd_directives
    ),
    code!(
        "hermes_cli.gateway:_normalize_launchd_plist_for_comparison",
        normalize_launchd_plist_for_comparison
    ),
    code!(
        "hermes_cli.gateway:systemd_unit_is_current",
        systemd_unit_is_current
    ),
    code!(
        "hermes_cli.gateway:_retire_hermes_replace_dropin",
        retire_hermes_replace_dropin
    ),
    code!(
        "hermes_cli.gateway:refresh_systemd_unit_if_needed",
        refresh_systemd_unit_if_needed
    ),
    code!(
        "hermes_cli.gateway:_print_linger_enable_warning",
        print_linger_enable_warning
    ),
    code!(
        "hermes_cli.gateway:_ensure_linger_enabled",
        ensure_linger_enabled
    ),
    code!(
        "hermes_cli.gateway:_ensure_system_service_linger",
        ensure_system_service_linger
    ),
    code!(
        "hermes_cli.gateway:_select_systemd_scope",
        select_systemd_scope
    ),
    code!(
        "hermes_cli.gateway:_system_scope_wizard_would_need_root",
        system_scope_wizard_would_need_root
    ),
    code!(
        "hermes_cli.gateway:_print_system_scope_remediation",
        print_system_scope_remediation
    ),
    code!(
        "hermes_cli.gateway:_get_restart_drain_timeout",
        get_restart_drain_timeout
    ),
    code!(
        "hermes_cli.gateway:_agent_timeout_setting",
        agent_timeout_setting
    ),
    code!(
        "hermes_cli.gateway:_get_cron_drain_timeout",
        get_cron_drain_timeout
    ),
    code!(
        "hermes_cli.gateway:_get_restart_exit_wait_budget",
        get_restart_exit_wait_budget
    ),
    code!("hermes_cli.gateway:systemd_install", systemd_install),
    code!(
        "hermes_cli.gateway:_systemd_scope_preamble",
        systemd_scope_preamble
    ),
    code!(
        "hermes_cli.gateway:_systemd_unit_belongs_to_current_home",
        systemd_unit_belongs_to_current_home
    ),
    code!("hermes_cli.gateway:systemd_uninstall", systemd_uninstall),
    code!(
        "hermes_cli.gateway:_print_service_not_installed",
        print_service_not_installed
    ),
    code!(
        "hermes_cli.gateway:_require_service_installed",
        require_service_installed
    ),
    code!("hermes_cli.gateway:systemd_start", systemd_start),
    code!("hermes_cli.gateway:systemd_stop", systemd_stop),
    code!("hermes_cli.gateway:systemd_restart", systemd_restart),
    code!(
        "hermes_cli.gateway:_systemd_graceful_restart_action",
        systemd_graceful_restart_action
    ),
    code!(
        "hermes_cli.gateway:_systemd_reset_and_run",
        systemd_reset_and_run
    ),
    code!("hermes_cli.gateway:systemd_status", systemd_status),
    code!(
        "hermes_cli.gateway:_wait_for_gateway_exit",
        wait_for_gateway_exit
    ),
    code!(
        "hermes_cli.gateway:_wait_for_tcp_port_free",
        wait_for_tcp_port_free
    ),
    code!(
        "hermes_cli.gateway:_wait_for_api_server_port_free",
        wait_for_api_server_port_free
    ),
    code!(
        "hermes_cli.gateway:_is_official_docker_checkout",
        is_official_docker_checkout
    ),
    code!(
        "hermes_cli.gateway:_running_under_gateway_supervisor",
        running_under_gateway_supervisor
    ),
    code!(
        "hermes_cli.gateway:host_multiplexer_serving",
        host_multiplexer_serving
    ),
    code!(
        "hermes_cli.gateway:_served_by_another_host_gateway",
        served_by_another_host_gateway
    ),
    code!(
        "hermes_cli.gateway:named_profile_served_by_running_multiplexer",
        named_profile_served_by_running_multiplexer
    ),
    code!(
        "hermes_cli.gateway:_served_profile_needs_no_service",
        served_profile_needs_no_service
    ),
    code!(
        "hermes_cli.gateway:_named_profile_refused_under_multiplexer",
        named_profile_refused_under_multiplexer
    ),
    code!(
        "hermes_cli.gateway:_guard_named_profile_under_multiplexer",
        guard_named_profile_under_multiplexer
    ),
    code!(
        "hermes_cli.gateway:_host_decision_exit_code",
        host_decision_exit_code
    ),
    code!(
        "hermes_cli.gateway:_attach_to_host_gateway_or_guard",
        attach_to_host_gateway_or_guard
    ),
    code!(
        "hermes_cli.gateway:_guard_supervised_gateway_conflict",
        guard_supervised_gateway_conflict
    ),
    code!(
        "hermes_cli.gateway:_guard_existing_gateway_process_conflict",
        guard_existing_gateway_process_conflict
    ),
    code!(
        "hermes_cli.gateway:_guard_official_docker_root_gateway",
        guard_official_docker_root_gateway
    ),
    code!(
        "hermes_cli.gateway:_apply_startup_watchdog_config",
        apply_startup_watchdog_config
    ),
    code!(
        "hermes_cli.gateway:_absorb_windows_console_controls",
        absorb_windows_console_controls
    ),
    code!("hermes_cli.gateway:_make_exit_diag", make_exit_diag),
    code!(
        "hermes_cli.gateway:_respawn_storm_backoff",
        respawn_storm_backoff
    ),
    code!("hermes_cli.gateway:run_gateway", run_gateway),
    code!(
        "hermes_cli.gateway:_runtime_health_lines",
        runtime_health_lines
    ),
    code!("hermes_cli.gateway:_print_info_lines", print_info_lines),
    code!("hermes_cli.gateway:_running_under_s6", running_under_s6),
    code!(
        "hermes_cli.gateway:_systemd_unit_installed",
        systemd_unit_installed
    ),
    code!(
        "hermes_cli.gateway:_is_service_installed",
        is_service_installed
    ),
    code!("hermes_cli.gateway:_is_service_running", is_service_running),
    code!("hermes_cli.gateway:_print_indented", print_indented),
    code!("hermes_cli.gateway:_service_backend", service_backend),
    code!(
        "hermes_cli.gateway:_dispatch_via_service_manager_if_s6",
        dispatch_via_service_manager_if_s6
    ),
    code!(
        "hermes_cli.gateway:_dispatch_all_via_service_manager_if_s6",
        dispatch_all_via_service_manager_if_s6
    ),
    code!("hermes_cli.gateway:gateway_command", gateway_command),
    code!(
        "hermes_cli.gateway:_maybe_redirect_run_to_s6_supervision",
        maybe_redirect_run_to_s6_supervision
    ),
    code!(
        "hermes_cli.gateway:_block_until_terminated",
        block_until_terminated
    ),
    code!(
        "hermes_cli.gateway:_installed_service_kind_for",
        installed_service_kind_for
    ),
    code!(
        "hermes_cli.gateway:_installed_service_kind",
        installed_service_kind
    ),
    code!(
        "hermes_cli.gateway:_stop_installed_service",
        stop_installed_service
    ),
    code!(
        "hermes_cli.gateway:_refuse_from_inside_gateway",
        refuse_from_inside_gateway
    ),
    code!("hermes_cli.gateway:_print_lines", print_lines),
    code!(
        "hermes_cli.gateway:_print_runtime_health",
        print_runtime_health
    ),
    code!("hermes_cli.gateway:_cmd_run", cmd_run),
    code!("hermes_cli.gateway:_cmd_setup", cmd_setup),
    code!("hermes_cli.gateway:_no_backend_exit", no_backend_exit),
    code!(
        "hermes_cli.gateway:_is_apt_termux_install",
        is_apt_termux_install
    ),
    code!(
        "hermes_cli.gateway:_service_mgmt_blocked",
        service_mgmt_blocked
    ),
    code!("hermes_cli.gateway:_handle_no_backend", handle_no_backend),
    code!(
        "hermes_cli.gateway:_install_systemd_from_cli",
        install_systemd_from_cli
    ),
    code!("hermes_cli.gateway:_cmd_install", cmd_install),
    code!("hermes_cli.gateway:_cmd_uninstall", cmd_uninstall),
    code!(
        "hermes_cli.gateway:_host_multiplexer_for_all_verb",
        host_multiplexer_for_all_verb
    ),
    code!(
        "hermes_cli.gateway:_host_multiplexer_is_ours",
        host_multiplexer_is_ours
    ),
    code!(
        "hermes_cli.gateway:_print_unfolded_gateway_note",
        print_unfolded_gateway_note
    ),
    code!("hermes_cli.gateway:_cmd_start", cmd_start),
    code!("hermes_cli.gateway:_cmd_stop", cmd_stop),
    code!(
        "hermes_cli.gateway:_stop_host_multiplexer",
        stop_host_multiplexer
    ),
    code!("hermes_cli.gateway:_restart_all", restart_all),
    code!(
        "hermes_cli.gateway:_restart_all_as_host",
        restart_all_as_host
    ),
    code!("hermes_cli.gateway:<lambda>:5203", lambda),
    code!("hermes_cli.gateway:_cmd_restart", cmd_restart),
    code!("hermes_cli.gateway:_status_host_kind", status_host_kind),
    code!("hermes_cli.gateway:_cmd_status", cmd_status),
    code!("hermes_cli.gateway:_cmd_list", cmd_list),
    code!("hermes_cli.gateway:_cmd_migrate_legacy", cmd_migrate_legacy),
    code!("hermes_cli.gateway:_cmd_migrate", cmd_migrate),
    code!(
        "hermes_cli.gateway:_gateway_command_inner",
        gateway_command_inner
    ),
];
