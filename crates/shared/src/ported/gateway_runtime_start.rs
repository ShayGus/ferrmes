//! `hermes_cli.gateway_runtime_start` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_start:_noop_reap_in_background`
fn noop_reap_in_background(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.gateway_runtime_start:strip_supervisor_markers`
fn strip_supervisor_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let gateway_profile_pin_env = world
            .look_up("terminal_backends.local_env_policy:GATEWAY_PROFILE_PIN_ENV")
            .await?;
        let strip_supervised_process_identity = world
            .look_up("terminal_backends.local_env_policy:strip_supervised_process_identity")
            .await?;
        world
            .call(
                &strip_supervised_process_identity,
                "__call__",
                Args::new([env.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&env, "get", Args::new([text("INVOCATION_ID")]))
                    .await?,
            )
            .await?
        {
            put_item(world, &env, &gateway_profile_pin_env, text("1")).await?;
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.gateway_runtime_start:SUPERVISOR_MARKER_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            world
                .call(&env, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        Ok(env.clone())
    })
}

/// `hermes_cli.gateway_runtime_start:_daemon_python`
fn daemon_python(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let home = locals.take("home");
        let get_python_path = world.look_up("hermes_cli.gateway:get_python_path").await?;
        let pm_env = call(
            world,
            "importlib:import_module",
            Args::new([text("pm.environments")]),
        )
        .await?;
        if !world
            .call(&pm_env, "named_install_state_dir", Args::default())
            .await?
            .is_none()
        {
            return world.look_up("sys:executable").await;
        }
        let mut done_1 = block(async {
            let committed_under = call(
                world,
                "builtins:getattr",
                Args::new([pm_env.clone(), text("committed_venv_under"), Val::None]),
            )
            .await?;
            let mut venv = Val::None;
            if !committed_under.is_none() {
                venv = world
                    .call(
                        &committed_under,
                        "__call__",
                        Args::new([root.clone(), home.clone()]),
                    )
                    .await?;
            } else {
                let get_default_hermes_root = world
                    .look_up("hermes_constants:get_default_hermes_root")
                    .await?;
                let state = op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &get_default_hermes_root,
                                "__call__",
                                Args::default().with("home", home.clone()),
                            )
                            .await?,
                        &text("installs"),
                    )
                    .await?,
                    &world
                        .call(&pm_env, "install_key", Args::new([root.clone()]))
                        .await?,
                )
                .await?;
                venv = {
                    let first_2 = world
                        .call(&pm_env, "_read_recorded_venv", Args::new([state.clone()]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world
                            .call(&pm_env, "payload_venv", Args::new([root.clone()]))
                            .await?
                    }
                };
            }
            if venv.is_none() {
                return Ok(Flow::Return(world.look_up("sys:executable").await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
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
        world
            .call(&get_python_path, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.gateway_runtime_start:unmanaged_run_flags`
fn unmanaged_run_flags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let idle_exit = locals.take("idle_exit");
        let sessions_only = locals.take("sessions_only");
        let force = locals.take("force");
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(&if world.is_true(&idle_exit).await? {
                        call(
                            world,
                            "hermes_cli.gateway_runtime_start:on_demand_run_flags",
                            Args::new([sessions_only.clone()]),
                        )
                        .await?
                    } else {
                        item(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_runtime_start:ON_DEMAND_RUN_FLAGS")
                                .await?,
                            &slice(world, Val::None, Val::Int(1), Val::None).await?,
                        )
                        .await?
                    })
                    .await?,
            );
            all_1.extend(
                world
                    .items(&if world.is_true(&force).await? {
                        list(vec![text("--force")])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.gateway_runtime_start:on_demand_run_flags`
fn on_demand_run_flags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions_only = locals.take("sessions_only");
        Ok(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .look_up("hermes_cli.gateway_runtime_start:ON_DEMAND_RUN_FLAGS")
                            .await?,
                    )
                    .await?,
            );
            all_1.extend(
                world
                    .items(&if world.is_true(&sessions_only).await? {
                        Val::tuple([world
                            .look_up("hermes_cli.gateway_runtime_start:SESSIONS_ONLY_RUN_FLAG")
                            .await?])
                    } else {
                        Val::tuple([])
                    })
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.gateway_runtime_start:spawn_unmanaged_gateway`
fn spawn_unmanaged_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let deadline = locals.take("deadline");
        let idle_exit = locals.take("idle_exit");
        let force = locals.take("force");
        let sessions_only = locals.take("sessions_only");
        let token_elevation_type_default = world
            .look_up("hermes_dir_acl:TOKEN_ELEVATION_TYPE_DEFAULT")
            .await?;
        let process_elevation_type = world
            .look_up("hermes_dir_acl:process_elevation_type")
            .await?;
        let process_is_elevated = world.look_up("hermes_dir_acl:process_is_elevated").await?;
        if world
            .is_true(
                &world
                    .call(&process_is_elevated, "__call__", Args::default())
                    .await?,
            )
            .await?
            && (!equal(
                world,
                &world
                    .call(&process_elevation_type, "__call__", Args::default())
                    .await?,
                &token_elevation_type_default,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_start:RuntimeStartError",
                    Args::new([text("client_elevated")]).with(
                        "detail",
                        world
                            .look_up("hermes_cli.gateway_runtime_start:CLIENT_ELEVATED_REMEDY")
                            .await?,
                    ),
                )
                .await?,
            )
            .await);
        }
        let home = world
            .call(&profile_home, "resolve", Args::default())
            .await?;
        let root = call(
            world,
            "hermes_cli.gateway_runtime_start:Path",
            Args::new([call(
                world,
                "hermes_cli.gateway_runtime_start:project_root_str",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let selector = if equal(
            world,
            &world.get(&home, "parent.name").await?,
            &text("profiles"),
        )
        .await?
        {
            list(vec![])
        } else {
            list(vec![text("--profile"), text("default")])
        };
        let mut command = list({
            let mut all_1 = Vec::new();
            all_1.push(
                call(
                    world,
                    "hermes_cli.gateway_runtime_start:_daemon_python",
                    Args::new([root.clone(), home.clone()]),
                )
                .await?,
            );
            all_1.push(text("-m"));
            all_1.push(text("hermes_cli.main"));
            all_1.extend(world.items(&selector).await?);
            all_1.push(text("gateway"));
            all_1.push(text("run"));
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_start:unmanaged_run_flags",
                            Args::default()
                                .with("idle_exit", idle_exit.clone())
                                .with("sessions_only", sessions_only.clone())
                                .with("force", force.clone()),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1
        });
        let gateway_child_env = world
            .look_up("terminal_backends.local:gateway_child_env")
            .await?;
        let env = world
            .call(
                &gateway_child_env,
                "__call__",
                Args::new([home.clone()]).with(
                    "base",
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.look_up("os:environ").await?]),
                    )
                    .await?,
                ),
            )
            .await?;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let windowless_gateway_restart_spec = world
                .look_up("hermes_cli.gateway_windows:windowless_gateway_restart_spec")
                .await?;
            let [part_2, part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &windowless_gateway_restart_spec,
                        "__call__",
                        Args::new([command.clone()]),
                    )
                    .await?,
            )
            .await?;
            command = part_2;
            let _unused = part_3;
            let overlay = part_4;
            if !world.is_true(&overlay).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_start:RuntimeStartError",
                        Args::new([text("windows_interpreter_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(&env, "update", Args::new([overlay.clone()]))
                .await?;
            let new_5 = text("1");
            put_item(
                world,
                &env,
                &world
                    .look_up("hermes_cli.gateway_runtime_start:_WINDOWS_GATEWAY_BREAKAWAY_ENV")
                    .await?,
                new_5,
            )
            .await?;
        }
        world
            .call(
                &env,
                "update",
                Args::default()
                    .with(
                        "HERMES_HOME",
                        call(world, "builtins:str", Args::new([home.clone()])).await?,
                    )
                    .with("HERMES_GATEWAY_DETACHED", text("1"))
                    .with("PYTHONIOENCODING", text("utf-8")),
            )
            .await?;
        let var_map = world.look_up("gateway.session_context:_VAR_MAP").await?;
        let carry_gateway_profile_pin = world
            .look_up("terminal_backends.local_env_policy:carry_gateway_profile_pin")
            .await?;
        world
            .call(
                &carry_gateway_profile_pin,
                "__call__",
                Args::new([env.clone()]),
            )
            .await?;
        let mut each_6 = Each::of(
            world,
            &Val::tuple({
                let mut all_8 = Vec::new();
                all_8.extend(
                    world
                        .items(
                            &world
                                .look_up("hermes_cli.gateway_runtime_start:DAEMON_STRIPPED_ENV")
                                .await?,
                        )
                        .await?,
                );
                all_8.extend(world.items(&var_map).await?);
                all_8
            }),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let key = thing_7;
            world
                .call(&env, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        call(
            world,
            "hermes_cli.gateway_runtime_start:remaining",
            Args::new([deadline.clone()]),
        )
        .await?;
        let logs = op(world, Op::Div, &home, &text("logs")).await?;
        world
            .call(
                &logs,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            let mut job = Val::None;
            if world
                .is_true(&{
                    job = call(
                        world,
                        "hermes_cli.gateway_runtime_start:start_gateway_job",
                        Args::new([command.clone()])
                            .with("env", env.clone())
                            .with("cwd", root.clone())
                            .with(
                                "log_path",
                                op(world, Op::Div, &logs, &text("gateway-stdio.log")).await?,
                            )
                            .with("deadline", deadline.clone()),
                    )
                    .await?;
                    job.clone()
                })
                .await?
            {
                return Ok(job.clone());
            }
        }
        let mut output = Val::None;
        let mut exc = Val::None;
        let mut done_9 = block(async {
            output = world
                .call(
                    &op(world, Op::Div, &logs, &text("gateway-stdio.log")).await?,
                    "open",
                    Args::new([text("ab")]).with("buffering", Val::Int(0)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_10.clone());
                done_9 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_start:RuntimeStartError",
                            Args::new([text("stdio_log_unavailable")]).with(
                                "detail",
                                call(
                                    world,
                                    "hermes_cli.gateway_runtime_start:os_refusal",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            ),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut child = Val::None;
        let scope_11 = output.clone();
        enter(world, &scope_11).await?;
        let done_12 = block(async {
            call(
                world,
                "hermes_cli.gateway_runtime_start:remaining",
                Args::new([deadline.clone()]),
            )
            .await?;
            let mut done_13 = block(async {
                child = call(
                    world,
                    "subprocess:Popen",
                    Args::new([command.clone()])
                        .with("cwd", root.clone())
                        .with("env", env.clone())
                        .with("close_fds", Val::Bool(true))
                        .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                        .with("stdout", output.clone())
                        .with("stderr", output.clone())
                        .all_named(
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_start:windows_detach_popen_kwargs",
                                Args::default(),
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_13 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_14.clone());
                    done_13 = block(async {
                        let reason =
                            if equal(world, &world.look_up("sys:platform").await?, &text("win32"))
                                .await?
                            {
                                text("windows_breakaway_unavailable")
                            } else {
                                text("spawn_failed")
                            };
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_start:RuntimeStartError",
                                Args::new([reason.clone()]).with(
                                    "detail",
                                    call(
                                        world,
                                        "hermes_cli.gateway_runtime_start:os_refusal",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_13? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_11, done_12).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.gateway_runtime_start:reap_in_background",
            Args::new([child.clone()]),
        )
        .await?;
        Ok(child.clone())
    })
}

/// `hermes_cli.gateway_runtime_start:os_refusal`
fn os_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let winerror = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("winerror"), Val::None]),
        )
        .await?;
        let code_ = if !winerror.is_none() {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("WinError ");
                shown_1 += &shown(world, &winerror, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            if !world.get(&exc, "errno").await?.is_none() {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("errno ");
                    shown_2 += &shown(world, &world.get(&exc, "errno").await?, ' ', "").await?;
                    Val::from(shown_2)
                }
            } else {
                Val::None
            }
        };
        Ok({
            let first_3 = world
                .call(
                    &text(": "),
                    "join",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &Val::tuple([code_.clone(), world.get(&exc, "strerror").await?]),
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let part = thing_6;
                            if !world.is_true(&part).await? {
                                continue;
                            }
                            all_4.push(part.clone());
                        }
                        all_4
                    })]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.gateway_runtime_start:start_detached_replacement`
fn start_detached_replacement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let force = locals.take("force");
        let time = world.look_up("time").await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway_runtime_start:spawn_unmanaged_gateway",
                Args::new([profile_home.clone()])
                    .with(
                        "deadline",
                        op(
                            world,
                            Op::Add,
                            &world.call(&time, "monotonic", Args::default()).await?,
                            &Val::Int(30),
                        )
                        .await?,
                    )
                    .with("force", force.clone()),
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
                    .look_up("hermes_cli.gateway_runtime_start:RuntimeStartError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([op(
                            world,
                            Op::Add,
                            &{
                                let mut shown_3 = String::new();
                                shown_3
                                    .push_str("✗ Could not start the gateway in the background: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            },
                            &if world.is_true(&world.get(&exc, "detail").await?).await? {
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str(". ");
                                    shown_4 +=
                                        &shown(world, &world.get(&exc, "detail").await?, ' ', "")
                                            .await?;
                                    Val::from(shown_4)
                                }
                            } else {
                                text("")
                            },
                        )
                        .await?])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:TimeoutError")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text(
                            "✗ Could not start the gateway in the background: deadline",
                        )])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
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
            "builtins:print",
            Args::new([text("✓ Started the gateway in the background")]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.gateway_runtime_start:stdio_log_path`
fn stdio_log_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &profile_home, &text("logs")).await?,
            &text("gateway-stdio.log"),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_start:stdio_log_size`
fn stdio_log_size(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway_runtime_start:stdio_log_path",
                                    Args::new([profile_home.clone()]),
                                )
                                .await?,
                                "stat",
                                Args::default(),
                            )
                            .await?,
                        "st_size",
                    )
                    .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_start:startup_failure_report`
fn startup_failure_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let offset = locals.take("offset");
        let status = locals.take("status");
        let pid = locals.take("pid");
        let mut path = call(
            world,
            "hermes_cli.gateway_runtime_start:stdio_log_path",
            Args::new([profile_home.clone()]),
        )
        .await?;
        let mut text_ = Val::None;
        let mut done_1 = block(async {
            let scope_2 = world.call(&path, "open", Args::new([text("rb")])).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let log = entered_4;
                world
                    .call(
                        &log,
                        "seek",
                        Args::new([call(
                            world,
                            "builtins:max",
                            Args::new([
                                offset.clone(),
                                op(
                                    world,
                                    Op::Sub,
                                    &world
                                        .get(
                                            &world.call(&path, "stat", Args::default()).await?,
                                            "st_size",
                                        )
                                        .await?,
                                    &world
                                        .look_up("hermes_cli.gateway_runtime_start:_TAIL_BYTES")
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                text_ = world
                    .call(
                        &world.call(&log, "read", Args::default()).await?,
                        "decode",
                        Args::new([text("utf-8")]).with("errors", text("replace")),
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
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    text_ = text("");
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
        let mut lines = item(
            world,
            &list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &world.call(&text_, "splitlines", Args::default()).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let line = thing_8;
                    if !(world
                        .is_true(&world.call(&line, "strip", Args::default()).await?)
                        .await?
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &world.call(&line, "lstrip", Args::default()).await?,
                                        "startswith",
                                        Args::new([world
                                            .look_up(
                                                "hermes_cli.gateway_runtime_start:_BANNER_PREFIXES",
                                            )
                                            .await?]),
                                    )
                                    .await?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    all_6.push(world.call(&line, "rstrip", Args::default()).await?);
                }
                all_6
            }),
            &slice(
                world,
                negative(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_runtime_start:_TAIL_LINES")
                        .await?,
                )
                .await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        if !world.is_true(&lines).await? {
            let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            let status_file = {
                let first_9 = world
                    .call(
                        &read_runtime_status,
                        "__call__",
                        Args::new([
                            op(world, Op::Div, &profile_home, &text("gateway_state.json")).await?,
                        ]),
                    )
                    .await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    NewDict::default().done()
                }
            };
            if world
                .is_true(
                    &world
                        .call(&status_file, "get", Args::new([text("exit_reason")]))
                        .await?,
                )
                .await?
                && !pid.is_none()
                && (equal(
                    world,
                    &world
                        .call(&status_file, "get", Args::new([text("pid")]))
                        .await?,
                    &pid,
                )
                .await?)
            {
                lines = list(vec![
                    item(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &status_file, &text("exit_reason")).await?]),
                        )
                        .await?,
                        &slice(world, Val::None, Val::Int(2000), Val::None).await?,
                    )
                    .await?,
                ]);
                path = op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &profile_home, &text("logs")).await?,
                    &text("gateway.log"),
                )
                .await?;
            }
        }
        let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
        let tail = world
            .call(
                &redact_sensitive_text,
                "__call__",
                Args::new([world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?])
                .with("force", Val::Bool(true))
                .with("redact_url_credentials", Val::Bool(true)),
            )
            .await?;
        let see = if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            {
                let mut shown_10 = String::new();
                shown_10.push_str("type \"");
                shown_10 += &shown(world, &path, ' ', "").await?;
                shown_10.push_str("\"");
                Val::from(shown_10)
            }
        } else {
            {
                let mut shown_11 = String::new();
                shown_11.push_str("tail -n 200 '");
                shown_11 += &shown(world, &path, ' ', "").await?;
                shown_11.push_str("'");
                Val::from(shown_11)
            }
        };
        let body = if world.is_true(&tail).await? {
            world
                .call(
                    &text("\n"),
                    "join",
                    Args::new([list({
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(
                            world,
                            &world.call(&tail, "splitlines", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let line = thing_14;
                            all_12.push(op(world, Op::Add, &text("  "), &line).await?);
                        }
                        all_12
                    })]),
                )
                .await?
        } else {
            text("  (it wrote no output)")
        };
        Ok({
            let mut shown_15 = String::new();
            shown_15.push_str("the gateway exited with status ");
            shown_15 += &shown(world, &status, ' ', "").await?;
            shown_15.push_str(" before it could serve:\n");
            shown_15 += &shown(world, &body, ' ', "").await?;
            shown_15.push_str("\nFull log: ");
            shown_15 += &shown(world, &see, ' ', "").await?;
            Val::from(shown_15)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime_start:_noop_reap_in_background",
        noop_reap_in_background
    ),
    code!(
        "hermes_cli.gateway_runtime_start:strip_supervisor_markers",
        strip_supervisor_markers
    ),
    code!(
        "hermes_cli.gateway_runtime_start:_daemon_python",
        daemon_python
    ),
    code!(
        "hermes_cli.gateway_runtime_start:unmanaged_run_flags",
        unmanaged_run_flags
    ),
    code!(
        "hermes_cli.gateway_runtime_start:on_demand_run_flags",
        on_demand_run_flags
    ),
    code!(
        "hermes_cli.gateway_runtime_start:spawn_unmanaged_gateway",
        spawn_unmanaged_gateway
    ),
    code!("hermes_cli.gateway_runtime_start:os_refusal", os_refusal),
    code!(
        "hermes_cli.gateway_runtime_start:start_detached_replacement",
        start_detached_replacement
    ),
    code!(
        "hermes_cli.gateway_runtime_start:stdio_log_path",
        stdio_log_path
    ),
    code!(
        "hermes_cli.gateway_runtime_start:stdio_log_size",
        stdio_log_size
    ),
    code!(
        "hermes_cli.gateway_runtime_start:startup_failure_report",
        startup_failure_report
    ),
];
