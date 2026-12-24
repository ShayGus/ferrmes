//! `hermes_cli.service_manager` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.service_manager:validate_profile_name`
fn validate_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("profile name must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([name.clone()])).await?,
            &world
                .look_up("hermes_cli.service_manager:_MAX_PROFILE_LEN")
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
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("profile name too long (");
                        shown_1 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([name.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" > ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.service_manager:_MAX_PROFILE_LEN")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.service_manager:_VALID_PROFILE_RE")
                            .await?,
                        "match",
                        Args::new([name.clone()]),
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
                        let mut shown_2 = String::new();
                        shown_2.push_str("profile name must match [a-z0-9][a-z0-9_-]*, got ");
                        shown_2 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:ServiceManager.start`
fn service_manager_start(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.stop`
fn service_manager_stop(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.restart`
fn service_manager_restart(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.is_running`
fn service_manager_is_running(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.supports_runtime_registration`
fn service_manager_supports_runtime_registration(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.register_profile_gateway`
fn service_manager_register_profile_gateway(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.unregister_profile_gateway`
fn service_manager_unregister_profile_gateway(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:ServiceManager.list_profile_gateways`
fn service_manager_list_profile_gateways(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.service_manager:detect_service_manager`
fn detect_service_manager(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_macos = world.look_up("hermes_cli.gateway:is_macos").await?;
        let is_windows = world.look_up("hermes_cli.gateway:is_windows").await?;
        let supports_systemd_services = world
            .look_up("hermes_cli.gateway:supports_systemd_services")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.service_manager:_s6_running",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("s6"));
        }
        if world
            .is_true(&world.call(&is_windows, "__call__", Args::default()).await?)
            .await?
        {
            return Ok(text("windows"));
        }
        if world
            .is_true(&world.call(&is_macos, "__call__", Args::default()).await?)
            .await?
        {
            return Ok(text("launchd"));
        }
        if world
            .is_true(
                &world
                    .call(&supports_systemd_services, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(text("systemd"));
        }
        Ok(text("none"))
    })
}

/// `hermes_cli.service_manager:_s6_running`
fn s6_running(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut comm = Val::None;
        let mut done_1 = block(async {
            comm = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.service_manager:Path",
                                Args::new([text("/proc/1/comm")]),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8")),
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
            let first_3 = Val::Bool(equal(world, &comm, &text("s6-svscan")).await?);
            if world.is_true(&first_3).await? {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.service_manager:Path",
                            Args::new([text("/run/s6/basedir")]),
                        )
                        .await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.service_manager:_HostServiceManager._backend_module`
fn host_service_manager_backend_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let importlib = world.look_up("importlib").await?;
        let hermes_cli = world.look_up("hermes_cli").await?;
        world
            .call(
                &importlib,
                "import_module",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("hermes_cli.");
                    shown_1 += &shown(world, &world.get(&this, "_backend").await?, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        call(
            world,
            "builtins:getattr",
            Args::new([hermes_cli.clone(), world.get(&this, "_backend").await?]),
        )
        .await
    })
}

/// `hermes_cli.service_manager:_HostServiceManager._call`
fn host_service_manager_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let op_ = locals.take("op");
        world
            .call(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world
                            .call(&this, "_backend_module", Args::default())
                            .await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1 +=
                                &shown(world, &world.get(&this, "_fn_prefix").await?, ' ', "")
                                    .await?;
                            shown_1 += &shown(world, &op_, ' ', "").await?;
                            Val::from(shown_1)
                        },
                    ]),
                )
                .await?,
                "__call__",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.start`
fn host_service_manager_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_call", Args::new([text("start")]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.stop`
fn host_service_manager_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_call", Args::new([text("stop")]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.restart`
fn host_service_manager_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_call", Args::new([text("restart")]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.supports_runtime_registration`
fn host_service_manager_supports_runtime_registration(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.service_manager:_HostServiceManager._unsupported`
fn host_service_manager_unsupported(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let verb = locals.take("verb");
        call(
            world,
            "builtins:NotImplementedError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .get(
                            &call(world, "builtins:type", Args::new([this.clone()])).await?,
                            "__name__",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" does not support runtime profile gateway ");
                shown_1 += &shown(world, &verb, ' ', "").await?;
                shown_1.push_str(" (container-only feature)");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.register_profile_gateway`
fn host_service_manager_register_profile_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        return Err(raised(
            world,
            &world
                .call(&this, "_unsupported", Args::new([text("registration")]))
                .await?,
        )
        .await);
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.unregister_profile_gateway`
fn host_service_manager_unregister_profile_gateway(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        return Err(raised(
            world,
            &world
                .call(&this, "_unsupported", Args::new([text("unregistration")]))
                .await?,
        )
        .await);
    })
}

/// `hermes_cli.service_manager:_HostServiceManager.list_profile_gateways`
fn host_service_manager_list_profile_gateways(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(list(vec![])) })
}

/// `hermes_cli.service_manager:SystemdServiceManager.is_running`
fn systemd_service_manager_is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .call(&this, "_backend_module", Args::default())
                        .await?,
                    "_probe_systemd_service_running",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        let _unused = part_1;
        let running = part_2;
        Ok(running.clone())
    })
}

/// `hermes_cli.service_manager:LaunchdServiceManager.is_running`
fn launchd_service_manager_is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world
                    .call(&this, "_backend_module", Args::default())
                    .await?,
                "_probe_launchd_service_running",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.service_manager:WindowsServiceManager.install`
fn windows_service_manager_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let force = locals.take("force");
        let start_now = locals.take("start_now");
        let start_on_login = locals.take("start_on_login");
        let elevated_handoff = locals.take("elevated_handoff");
        world
            .call(
                &world
                    .call(&this, "_backend_module", Args::default())
                    .await?,
                "install",
                Args::default()
                    .with("force", force.clone())
                    .with("start_now", start_now.clone())
                    .with("start_on_login", start_on_login.clone())
                    .with("elevated_handoff", elevated_handoff.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:WindowsServiceManager.is_running`
fn windows_service_manager_is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let find_gateway_pids = world
            .look_up("hermes_cli.gateway:find_gateway_pids")
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&this, "_backend_module", Args::default())
                            .await?,
                        "is_installed",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&find_gateway_pids, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.service_manager:get_service_manager`
fn get_service_manager(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = world
            .call(
                &world
                    .look_up("hermes_cli.service_manager:_MANAGER_CLASSES")
                    .await?,
                "get",
                Args::new([call(
                    world,
                    "hermes_cli.service_manager:detect_service_manager",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
        if cls.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("no supported service manager detected")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&cls, "__call__", Args::default()).await
    })
}

/// `hermes_cli.service_manager:_profile_from_service`
fn profile_from_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &name,
                "removeprefix",
                Args::new([world
                    .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.service_manager:_profile_dir_for_gateway_service`
fn profile_dir_for_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let profile = call(
            world,
            "hermes_cli.service_manager:_profile_from_service",
            Args::new([name.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.service_manager:validate_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        let root = call(
            world,
            "hermes_cli.service_manager:profile_layout_root",
            Args::new([call(
                world,
                "hermes_cli.service_manager:Path",
                Args::new([call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_HOME"), text("/opt/data")]),
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        Ok(if equal(world, &profile, &text("default")).await? {
            root.clone()
        } else {
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &root, &text("profiles")).await?,
                &profile,
            )
            .await?
        })
    })
}

/// `hermes_cli.service_manager:_write_gateway_desired_state`
fn write_gateway_desired_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let desired_state = locals.take("desired_state");
        let profile_dir = call(
            world,
            "hermes_cli.service_manager:_profile_dir_for_gateway_service",
            Args::new([name.clone()]),
        )
        .await?;
        let state_file = op(world, Op::Div, &profile_dir, &text("gateway_state.json")).await?;
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&profile_dir, "exists", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut data = Val::None;
            let mut done_2 = block(async {
                data = if world
                    .is_true(&world.call(&state_file, "exists", Args::default()).await?)
                    .await?
                {
                    call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &state_file,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    NewDict::default().done()
                };
                if !(world
                    .is_instance(&data, &world.name("builtins:dict")?)
                    .await?)
                {
                    data = NewDict::default().done();
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.look_up("json:JSONDecodeError").await?,
                    ]),
                )
                .await?
                {
                    done_2 = block(async {
                        data = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            put_item(world, &data, &text("desired_state"), desired_state.clone()).await?;
            put_item(
                world,
                &data,
                &text("updated_at"),
                call(
                    world,
                    "builtins:int",
                    Args::new([call(world, "time:time", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            let tmp = world
                .call(
                    &state_file,
                    "with_suffix",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&state_file, "suffix").await?,
                        &text(".tmp"),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &tmp,
                    "write_text",
                    Args::new([op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "json:dumps",
                            Args::new([data.clone()])
                                .with("separators", Val::tuple([text(","), text(":")])),
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?])
                    .with("encoding", text("utf-8")),
                )
                .await?;
            world
                .call(&tmp, "replace", Args::new([state_file.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.service_manager:register_unregistered_profile_gateway`
fn register_unregistered_profile_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let profile = locals.take("profile");
        let profile_dir = call(
            world,
            "hermes_cli.service_manager:_profile_dir_for_gateway_service",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1 += &shown(world, &profile, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &profile_dir, &text("SOUL.md")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &mgr,
                "register_profile_gateway",
                Args::new([profile.clone()]).with("start_now", Val::Bool(false)),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.service_manager:_s6_run`
fn s6_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        let check = locals.take("check");
        call(
            world,
            "subprocess:run",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push({
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.service_manager:_S6_BIN_DIR")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("/");
                    shown_2 += &shown(world, &cmd, ' ', "").await?;
                    Val::from(shown_2)
                });
                all_1.extend(world.items(&args_).await?);
                all_1
            })])
            .with("check", check.clone())
            .with("capture_output", Val::Bool(true))
            .with("text", Val::Bool(true))
            .with("encoding", text("utf-8"))
            .with("errors", text("replace"))
            .with("timeout", timeout.clone()),
        )
        .await
    })
}

/// `hermes_cli.service_manager:s6_service_up`
fn s6_service_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service_dir = locals.take("service_dir");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "hermes_cli.service_manager:_s6_run",
                Args::new([
                    text("s6-svstat"),
                    text("-o"),
                    text("up"),
                    call(world, "builtins:str", Args::new([service_dir.clone()])).await?,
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
                    world.name("builtins:OSError")?,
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
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &world.get(&result, "stdout").await?,
                            "split",
                            Args::default(),
                        )
                        .await?,
                    &list(vec![text("true")]),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.service_manager:_root_hermes_account`
fn root_hermes_account(locals: Locals) -> BoxFuture<'static, Result> {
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
        {
            return Ok(Val::None);
        }
        let pwd = world.look_up("pwd").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&pwd, "getpwnam", Args::new([text("hermes")]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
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

/// `hermes_cli.service_manager:_chown_hermes`
fn chown_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let account = call(
            world,
            "hermes_cli.service_manager:_root_hermes_account",
            Args::default(),
        )
        .await?;
        if !account.is_none() {
            call(
                world,
                "os:chown",
                Args::new([
                    path.clone(),
                    world.get(&account, "pw_uid").await?,
                    world.get(&account, "pw_gid").await?,
                ])
                .with("follow_symlinks", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_require_root_controlled`
fn require_root_controlled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let private = locals.take("private");
        let st = call(world, "os:lstat", Args::new([path.clone()])).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "stat:S_ISDIR",
                    Args::new([world.get(&st, "st_mode").await?]),
                )
                .await?,
            )
            .await?)
            || (!equal(world, &world.get(&st, "st_uid").await?, &Val::Int(0)).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        shown_1.push_str(" must be a root-owned directory, not a symlink");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&private).await?
            && world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &world.get(&st, "st_mode").await?,
                        &Val::Int(63),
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
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &path, ' ', "").await?;
                        shown_2.push_str(" must not be accessible to group or others");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &world.get(&st, "st_mode").await?,
                    &Val::Int(18),
                )
                .await?,
            )
            .await?
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &world.get(&st, "st_mode").await?,
                        &world.look_up("stat:S_ISVTX").await?,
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
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &path, ' ', "").await?;
                        shown_3.push_str(" must not be writable by group or others");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(st.clone())
    })
}

/// `hermes_cli.service_manager:_root_staging_dir`
fn root_staging_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scandir = locals.take("scandir");
        let parent = world.get(&scandir, "parent").await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(parent.clone());
                all_3.extend(world.items(&world.get(&parent, "parents").await?).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ancestor = thing_2;
            call(
                world,
                "hermes_cli.service_manager:_require_root_controlled",
                Args::new([ancestor.clone()]).with("private", Val::Bool(false)),
            )
            .await?;
        }
        let staging = op(world, Op::Div, &parent, &{
            let mut shown_4 = String::new();
            shown_4.push_str(".");
            shown_4 += &shown(world, &world.get(&scandir, "name").await?, ' ', "").await?;
            shown_4.push_str(".staging");
            Val::from(shown_4)
        })
        .await?;
        let mut done_5 = block(async {
            call(
                world,
                "os:mkdir",
                Args::new([staging.clone(), Val::Int(448)]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:FileExistsError")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let st = call(
            world,
            "hermes_cli.service_manager:_require_root_controlled",
            Args::new([staging.clone()]).with("private", Val::Bool(true)),
        )
        .await?;
        if !equal(
            world,
            &world
                .get(
                    &call(world, "os:stat", Args::new([scandir.clone()])).await?,
                    "st_dev",
                )
                .await?,
            &world.get(&st, "st_dev").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &staging, ' ', "").await?;
                        shown_7.push_str(" and ");
                        shown_7 += &shown(world, &scandir, ' ', "").await?;
                        shown_7.push_str(" must share a filesystem for an atomic publish");
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(staging.clone())
    })
}

/// `hermes_cli.service_manager:_seed_supervise_skeleton`
fn seed_supervise_skeleton(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let svc_dir = locals.take("svc_dir");
        let mkdir_owned = Shared::of(world.closure(
            "hermes_cli.service_manager:_seed_supervise_skeleton.<locals>._mkdir_owned",
            &[],
            seed_supervise_skeleton_mkdir_owned,
            vec![
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "mode",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        ));
        let seed = world.closure(
            "hermes_cli.service_manager:_seed_supervise_skeleton.<locals>._seed",
            &[],
            seed_supervise_skeleton_seed,
            vec![Param {
                name: "root",
                kind: "",
                default: None,
            }],
            &[("_mkdir_owned", &mkdir_owned)],
        );
        world
            .call(&seed, "__call__", Args::new([svc_dir.clone()]))
            .await?;
        let log_dir = op(world, Op::Div, &svc_dir, &text("log")).await?;
        if world
            .is_true(&world.call(&log_dir, "is_dir", Args::default()).await?)
            .await?
        {
            world
                .call(&seed, "__call__", Args::new([log_dir.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_seed_supervise_skeleton.<locals>._mkdir_owned`
fn seed_supervise_skeleton_mkdir_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mode = locals.take("mode");
        if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &path,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(false))
                    .with("exist_ok", Val::Bool(false)),
            )
            .await?;
        world
            .call(&path, "chmod", Args::new([mode.clone()]))
            .await?;
        call(
            world,
            "hermes_cli.service_manager:_chown_hermes",
            Args::new([path.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:_seed_supervise_skeleton.<locals>._seed`
fn seed_supervise_skeleton_seed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mkdir_owned = locals.shared("_mkdir_owned");
        world
            .call(
                &mkdir_owned.get(),
                "__call__",
                Args::new([
                    op(world, Op::Div, &root, &text("event")).await?,
                    Val::Int(2008),
                ]),
            )
            .await?;
        let supervise = op(world, Op::Div, &root, &text("supervise")).await?;
        world
            .call(
                &mkdir_owned.get(),
                "__call__",
                Args::new([supervise.clone(), Val::Int(493)]),
            )
            .await?;
        world
            .call(
                &mkdir_owned.get(),
                "__call__",
                Args::new([
                    op(world, Op::Div, &supervise, &text("event")).await?,
                    Val::Int(2008),
                ]),
            )
            .await?;
        let control = op(world, Op::Div, &supervise, &text("control")).await?;
        if !(world
            .is_true(&world.call(&control, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "os:mkfifo",
                Args::new([control.clone(), Val::Int(432)]),
            )
            .await?;
            world
                .call(&control, "chmod", Args::new([Val::Int(432)]))
                .await?;
            call(
                world,
                "hermes_cli.service_manager:_chown_hermes",
                Args::new([control.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6Error.__init__`
fn s6_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let service = locals.take("service");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.service_manager:S6Error"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]),
            )
            .await?;
        world.set(&this, "service", service.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:GatewayNotRegisteredError.__init__`
fn gateway_not_registered_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        world.set(&this, "profile", profile.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.service_manager:GatewayNotRegisteredError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("no such gateway ");
                    shown_1 += &shown(world, &profile, 'r', "").await?;
                    shown_1.push_str(": register it with `hermes profile create ");
                    shown_1 += &shown(world, &profile, ' ', "").await?;
                    shown_1.push_str("` first, or pass an existing profile name via `-p <name>`");
                    Val::from(shown_1)
                }])
                .with("service", {
                    let mut shown_2 = String::new();
                    shown_2.push_str("gateway-");
                    shown_2 += &shown(world, &profile, ' ', "").await?;
                    Val::from(shown_2)
                }),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6CommandError.__init__`
fn s6_command_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let service = locals.take("service");
        let action = locals.take("action");
        let returncode = locals.take("returncode");
        let stderr = locals.take("stderr");
        world.set(&this, "action", action.clone()).await?;
        world.set(&this, "returncode", returncode.clone()).await?;
        world.set(&this, "stderr", stderr.clone()).await?;
        let mut message = {
            let mut shown_1 = String::new();
            shown_1.push_str("s6-svc ");
            shown_1 += &shown(world, &action, ' ', "").await?;
            shown_1.push_str(" on ");
            shown_1 += &shown(world, &service, 'r', "").await?;
            shown_1.push_str(" failed (rc=");
            shown_1 += &shown(world, &returncode, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        };
        if world
            .is_true(&world.call(&stderr, "strip", Args::default()).await?)
            .await?
        {
            message = change(world, Op::Add, &message, &{
                let mut shown_2 = String::new();
                shown_2.push_str(": ");
                shown_2 += &shown(
                    world,
                    &world.call(&stderr, "strip", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            })
            .await?;
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.service_manager:S6CommandError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]).with("service", service.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.__init__`
fn s6_service_manager_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scandir = locals.take("scandir");
        world.set(&this, "scandir", scandir.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._s6`
fn s6_service_manager_s6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        let check = locals.take("check");
        if !call(
            world,
            "hermes_cli.service_manager:_root_hermes_account",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return call(
                world,
                "hermes_cli.service_manager:_s6_run",
                Args::new([text("s6-setuidgid"), text("hermes"), {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.service_manager:_S6_BIN_DIR")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("/");
                    shown_1 += &shown(world, &cmd, ' ', "").await?;
                    Val::from(shown_1)
                }])
                .all(&args_, world)
                .await?
                .with("timeout", timeout.clone())
                .with("check", check.clone()),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.service_manager:_s6_run",
            Args::new([cmd.clone()])
                .all(&args_, world)
                .await?
                .with("timeout", timeout.clone())
                .with("check", check.clone()),
        )
        .await
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._service_dir`
fn s6_service_manager_service_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        call(
            world,
            "hermes_cli.service_manager:validate_profile_name",
            Args::new([profile.clone()]),
        )
        .await?;
        op(world, Op::Div, &world.get(&this, "scandir").await?, &{
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &profile, ' ', "").await?;
            Val::from(shown_1)
        })
        .await
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._render_run_script`
fn s6_service_manager_render_run_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let extra_env = locals.take("extra_env");
        let mut lines = list(vec![
            text("#!/command/with-contenv sh"),
            text("# shellcheck shell=sh"),
            text("set -e"),
            text("export HOME=/opt/data"),
            text("cd /opt/data"),
        ]);
        if contains(world, &extra_env, &text("PATH")).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("hermes_path=");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "shlex:quote",
                                Args::new([item(world, &extra_env, &text("PATH")).await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?;
        } else {
            lines = change(world, Op::Add, &lines, &list(vec![text("hermes_path=\":$PATH:\""), text("case \"$hermes_path\" in *:/opt/data/.local/bin:*) ;; *:/opt/hermes/.venv/bin:*) hermes_path=\"${hermes_path%%:/opt/hermes/.venv/bin:*}:/opt/hermes/.venv/bin:/opt/data/.local/bin:${hermes_path#*:/opt/hermes/.venv/bin:}\" ;; *) hermes_path=\":/opt/data/.local/bin$hermes_path\" ;; esac"), text("hermes_path=\"${hermes_path#:}\""), text("hermes_path=\"${hermes_path%:}\"")])).await?;
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&extra_env, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let k = part_4;
            let v = part_5;
            if !equal(world, &k, &text("PATH")).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("export ");
                            shown_6 += &shown(world, &k, ' ', "").await?;
                            shown_6.push_str("=");
                            shown_6 += &shown(
                                world,
                                &call(world, "shlex:quote", Args::new([v.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &lines,
                "append",
                Args::new([text("export HERMES_S6_SUPERVISED_CHILD=1")]),
            )
            .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([text("export HERMES_SUPERVISED_CHILD=1")]),
            )
            .await?;
        let mut gateway_cmd = Val::None;
        if equal(world, &profile, &text("default")).await? {
            gateway_cmd = text("hermes gateway run --replace");
        } else {
            gateway_cmd = {
                let mut shown_7 = String::new();
                shown_7.push_str("hermes -p ");
                shown_7 += &shown(
                    world,
                    &call(world, "shlex:quote", Args::new([profile.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" gateway run --replace");
                Val::from(shown_7)
            };
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str(
                        "[ \"$(/usr/bin/id -u)\" = 0 ] || { PATH=\"$hermes_path\"; exec ",
                    );
                    shown_8 += &shown(world, &gateway_cmd, ' ', "").await?;
                    shown_8.push_str("; }");
                    Val::from(shown_8)
                }]),
            )
            .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str(
                        "exec /command/s6-setuidgid hermes /usr/bin/env PATH=\"$hermes_path\" ",
                    );
                    shown_9 += &shown(world, &gateway_cmd, ' ', "").await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
        op(
            world,
            Op::Add,
            &world
                .call(&text("\n"), "join", Args::new([lines.clone()]))
                .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._render_finish_script`
fn s6_service_manager_render_finish_script(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gateway_fatal_config_exit_code = world
            .look_up("gateway.restart:GATEWAY_FATAL_CONFIG_EXIT_CODE")
            .await?;
        let code_ = gateway_fatal_config_exit_code.clone();
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("#!/command/with-contenv sh\n# shellcheck shell=sh\n# $1 = exit code from the run script.\n# Exit ");
            shown_1 += &shown(world, &code_, ' ', "").await?;
            shown_1.push_str(" (EX_CONFIG) = fatal config error — don't restart.\n# Exit 0 (clean stop) = intentional stop — don't restart.\nif [ \"$1\" = \"");
            shown_1 += &shown(world, &code_, ' ', "").await?;
            shown_1.push_str(
                "\" ]; then\n  exit 125\nfi\nif [ \"$1\" = \"0\" ]; then\n  exit 125\nfi\nexit 0\n",
            );
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._render_log_run`
fn s6_service_manager_render_log_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let prof = call(world, "shlex:quote", Args::new([profile.clone()])).await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("#!/command/with-contenv sh\n# shellcheck shell=sh\n: \"${HERMES_HOME:=/opt/data}\"\nlog_dir=\"$HERMES_HOME/logs/gateways/");
            shown_1 += &shown(world, &prof, ' ', "").await?;
            shown_1.push_str("\"\nif [ \"$(id -u)\" = 0 ]; then\n  s6-setuidgid hermes mkdir -p \"$log_dir\"\n  s6-setuidgid hermes rm -f \"$log_dir/lock\"\nelse\n  mkdir -p \"$log_dir\"\n  rm -f \"$log_dir/lock\"\nfi\n[ \"$(id -u)\" = 0 ] || exec s6-log 1 n10 s1000000 T \"$log_dir\"\nexec s6-setuidgid hermes s6-log 1 n10 s1000000 T \"$log_dir\"\n");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._run_svc`
fn s6_service_manager_run_svc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action_flag = locals.take("action_flag");
        let action_label = locals.take("action_label");
        let name = locals.take("name");
        let service_dir = op(world, Op::Div, &world.get(&this, "scandir").await?, &name).await?;
        if !(world
            .is_true(&world.call(&service_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.service_manager:GatewayNotRegisteredError",
                    Args::new([call(
                        world,
                        "hermes_cli.service_manager:_profile_from_service",
                        Args::new([name.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &this,
                    "_s6",
                    Args::new([
                        text("s6-svc"),
                        action_flag.clone(),
                        call(world, "builtins:str", Args::new([service_dir.clone()])).await?,
                    ])
                    .with("check", Val::Bool(true)),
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
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.service_manager:S6CommandError",
                            Args::default()
                                .with("service", name.clone())
                                .with("action", action_label.clone())
                                .with("returncode", world.get(&exc, "returncode").await?)
                                .with("stderr", {
                                    let first_3 = world.get(&exc, "stderr").await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.start`
fn s6_service_manager_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        world
            .call(
                &this,
                "_run_svc",
                Args::new([text("-u"), text("start"), name.clone()]),
            )
            .await?;
        call(
            world,
            "hermes_cli.service_manager:_write_gateway_desired_state",
            Args::new([name.clone(), text("running")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._svstat_fields`
fn s6_service_manager_svstat_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let fields = locals.take("fields");
        let result = world
            .call(
                &this,
                "_s6",
                Args::new([
                    text("s6-svstat"),
                    text("-o"),
                    world
                        .call(&text(","), "join", Args::new([fields.clone()]))
                        .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([
                            op(world, Op::Div, &world.get(&this, "scandir").await?, &name).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let values = world
            .call(
                &world.get(&result, "stdout").await?,
                "split",
                Args::default(),
            )
            .await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([values.clone()])).await?,
                &call(world, "builtins:len", Args::new([fields.clone()])).await?,
            )
            .await?
            {
                values.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.service_manager:S6ServiceManager._supervised_pid`
fn s6_service_manager_supervised_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            let values = world
                .call(
                    &this,
                    "_svstat_fields",
                    Args::new([name.clone(), text("pid")]),
                )
                .await?;
            pid = if world.is_true(&values).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &values, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::Int(0)
            };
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

/// `hermes_cli.service_manager:S6ServiceManager.stop`
fn s6_service_manager_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let pid = world
            .call(&this, "_supervised_pid", Args::new([name.clone()]))
            .await?;
        if !pid.is_none() {
            let mut done_1 = block(async {
                let write_planned_stop_marker = world
                    .look_up("gateway.status:write_planned_stop_marker")
                    .await?;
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
        }
        world
            .call(
                &this,
                "_run_svc",
                Args::new([text("-d"), text("stop"), name.clone()]),
            )
            .await?;
        call(
            world,
            "hermes_cli.service_manager:_write_gateway_desired_state",
            Args::new([name.clone(), text("stopped")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.restart`
fn s6_service_manager_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        world
            .call(
                &this,
                "_run_svc",
                Args::new([text("-t"), text("restart"), name.clone()]),
            )
            .await?;
        call(
            world,
            "hermes_cli.service_manager:_write_gateway_desired_state",
            Args::new([name.clone(), text("running")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.is_running`
fn s6_service_manager_is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let values = world
            .call(
                &this,
                "_svstat_fields",
                Args::new([name.clone(), text("up")]),
            )
            .await?;
        Ok(Val::Bool(
            equal(world, &values, &list(vec![text("true")])).await?,
        ))
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.supports_runtime_registration`
fn s6_service_manager_supports_runtime_registration(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `hermes_cli.service_manager:S6ServiceManager.register_profile_gateway`
fn s6_service_manager_register_profile_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let extra_env = locals.take("extra_env");
        let start_now = locals.take("start_now");
        let svc_dir = world
            .call(&this, "_service_dir", Args::new([profile.clone()]))
            .await?;
        if world
            .is_true(&call(world, "posixpath:lexists", Args::new([svc_dir.clone()])).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("profile gateway ");
                        shown_1 += &shown(world, &profile, 'r', "").await?;
                        shown_1.push_str(" already registered at ");
                        shown_1 += &shown(world, &svc_dir, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut tmp_dir = Val::None;
        if !call(
            world,
            "hermes_cli.service_manager:_root_hermes_account",
            Args::default(),
        )
        .await?
        .is_none()
        {
            tmp_dir = call(
                world,
                "hermes_cli.service_manager:Path",
                Args::new([call(
                    world,
                    "tempfile:mkdtemp",
                    Args::default()
                        .with("prefix", {
                            let mut shown_2 = String::new();
                            shown_2 +=
                                &shown(world, &world.get(&svc_dir, "name").await?, ' ', "").await?;
                            shown_2.push_str(".");
                            Val::from(shown_2)
                        })
                        .with(
                            "dir",
                            call(
                                world,
                                "hermes_cli.service_manager:_root_staging_dir",
                                Args::new([world.get(&this, "scandir").await?]),
                            )
                            .await?,
                        ),
                )
                .await?]),
            )
            .await?;
        } else {
            tmp_dir = world
                .call(
                    &svc_dir,
                    "with_name",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("."),
                            &world.get(&svc_dir, "name").await?,
                        )
                        .await?,
                        &text(".tmp"),
                    )
                    .await?]),
                )
                .await?;
            if world
                .is_true(&world.call(&tmp_dir, "exists", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "shutil:rmtree",
                    Args::new([tmp_dir.clone()]).with("ignore_errors", Val::Bool(true)),
                )
                .await?;
            }
            world
                .call(
                    &tmp_dir,
                    "mkdir",
                    Args::default().with("parents", Val::Bool(true)),
                )
                .await?;
        }
        let write_script = world.closure("hermes_cli.service_manager:S6ServiceManager.register_profile_gateway.<locals>._write_script", &[], s6_service_manager_register_profile_gateway_write_script, vec![Param { name: "path", kind: "", default: None }, Param { name: "text", kind: "", default: None }], &[]);
        let mut done_3 = block(async {
            world
                .call(
                    &op(world, Op::Div, &tmp_dir, &text("type")).await?,
                    "write_text",
                    Args::new([text("longrun\n")]).with("encoding", text("utf-8")),
                )
                .await?;
            world
                .call(
                    &write_script,
                    "__call__",
                    Args::new([
                        op(world, Op::Div, &tmp_dir, &text("run")).await?,
                        world
                            .call(
                                &this,
                                "_render_run_script",
                                Args::new([profile.clone(), {
                                    let first_4 = extra_env.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        NewDict::default().done()
                                    }
                                }]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &write_script,
                    "__call__",
                    Args::new([
                        op(world, Op::Div, &tmp_dir, &text("finish")).await?,
                        world
                            .call(&this, "_render_finish_script", Args::default())
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &op(world, Op::Div, &tmp_dir, &text("log")).await?,
                    "mkdir",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &write_script,
                    "__call__",
                    Args::new([
                        op(
                            world,
                            Op::Div,
                            &op(world, Op::Div, &tmp_dir, &text("log")).await?,
                            &text("run"),
                        )
                        .await?,
                        world
                            .call(&this, "_render_log_run", Args::new([profile.clone()]))
                            .await?,
                    ]),
                )
                .await?;
            call(
                world,
                "hermes_cli.service_manager:_seed_supervise_skeleton",
                Args::new([tmp_dir.clone()]),
            )
            .await?;
            if !world.is_true(&start_now).await? {
                world
                    .call(
                        &op(world, Op::Div, &tmp_dir, &text("down")).await?,
                        "touch",
                        Args::default(),
                    )
                    .await?;
            }
            let mut each_5 = Each::of(
                world,
                &list({
                    let mut all_7 = Vec::new();
                    all_7.push(tmp_dir.clone());
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .call(&tmp_dir, "rglob", Args::new([text("*")]))
                                    .await?,
                            )
                            .await?,
                    );
                    all_7
                }),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let path = thing_6;
                if world
                    .is_true(&world.call(&path, "is_dir", Args::default()).await?)
                    .await?
                    && (contains(
                        world,
                        &Val::tuple([
                            tmp_dir.clone(),
                            op(world, Op::Div, &tmp_dir, &text("log")).await?,
                        ]),
                        &path,
                    )
                    .await?)
                {
                    world
                        .call(&path, "chmod", Args::new([Val::Int(493)]))
                        .await?;
                }
                call(
                    world,
                    "hermes_cli.service_manager:_chown_hermes",
                    Args::new([path.clone()]),
                )
                .await?;
            }
            call(
                world,
                "os:rename",
                Args::new([tmp_dir.clone(), svc_dir.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([tmp_dir.clone()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let result = world
            .call(
                &this,
                "_s6",
                Args::new([
                    text("s6-svscanctl"),
                    text("-a"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "scandir").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            call(
                world,
                "shutil:rmtree",
                Args::new([svc_dir.clone()]).with("ignore_errors", Val::Bool(true)),
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("s6-svscanctl failed: ");
                        shown_9 += &shown(
                            world,
                            &{
                                let first_10 = world.get(&result, "stderr").await?;
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    world.get(&result, "stdout").await?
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
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.register_profile_gateway.<locals>._write_script`
fn s6_service_manager_register_profile_gateway_write_script(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let text_ = locals.take("text");
        world
            .call(
                &path,
                "write_text",
                Args::new([text_.clone()]).with("encoding", text("utf-8")),
            )
            .await?;
        world
            .call(&path, "chmod", Args::new([Val::Int(493)]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.unregister_profile_gateway`
fn s6_service_manager_unregister_profile_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let svc_dir = world
            .call(&this, "_service_dir", Args::new([profile.clone()]))
            .await?;
        if !(world
            .is_true(&world.call(&svc_dir, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_s6",
                Args::new([
                    text("s6-svc"),
                    text("-d"),
                    call(world, "builtins:str", Args::new([svc_dir.clone()])).await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "_s6",
                Args::new([
                    text("s6-svwait"),
                    text("-D"),
                    text("-t"),
                    text("10000"),
                    call(world, "builtins:str", Args::new([svc_dir.clone()])).await?,
                ])
                .with("timeout", Val::Int(15)),
            )
            .await?;
        world
            .call(
                &this,
                "_s6",
                Args::new([
                    text("s6-svscanctl"),
                    text("-an"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "scandir").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        call(world, "time:sleep", Args::new([Val::Float(0.2)])).await?;
        call(
            world,
            "shutil:rmtree",
            Args::new([svc_dir.clone()]).with("ignore_errors", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.service_manager:S6ServiceManager.list_profile_gateways`
fn s6_service_manager_list_profile_gateways(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scandir").await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "scandir").await?,
                        "iterdir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&entry, "name").await?,
                                "startswith",
                                Args::new([text(".")]),
                            )
                            .await?,
                    )
                    .await?)
                    && world
                        .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&entry, "name").await?,
                                    "startswith",
                                    Args::new([world
                                        .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(
                    item(
                        world,
                        &world.get(&entry, "name").await?,
                        &slice(
                            world,
                            call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
                                    .await?]),
                            )
                            .await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.service_manager:validate_profile_name",
        validate_profile_name
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.start",
        service_manager_start
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.stop",
        service_manager_stop
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.restart",
        service_manager_restart
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.is_running",
        service_manager_is_running
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.supports_runtime_registration",
        service_manager_supports_runtime_registration
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.register_profile_gateway",
        service_manager_register_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.unregister_profile_gateway",
        service_manager_unregister_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:ServiceManager.list_profile_gateways",
        service_manager_list_profile_gateways
    ),
    code!(
        "hermes_cli.service_manager:detect_service_manager",
        detect_service_manager
    ),
    code!("hermes_cli.service_manager:_s6_running", s6_running),
    code!(
        "hermes_cli.service_manager:_HostServiceManager._backend_module",
        host_service_manager_backend_module
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager._call",
        host_service_manager_call
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.start",
        host_service_manager_start
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.stop",
        host_service_manager_stop
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.restart",
        host_service_manager_restart
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.supports_runtime_registration",
        host_service_manager_supports_runtime_registration
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager._unsupported",
        host_service_manager_unsupported
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.register_profile_gateway",
        host_service_manager_register_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.unregister_profile_gateway",
        host_service_manager_unregister_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:_HostServiceManager.list_profile_gateways",
        host_service_manager_list_profile_gateways
    ),
    code!(
        "hermes_cli.service_manager:SystemdServiceManager.is_running",
        systemd_service_manager_is_running
    ),
    code!(
        "hermes_cli.service_manager:LaunchdServiceManager.is_running",
        launchd_service_manager_is_running
    ),
    code!(
        "hermes_cli.service_manager:WindowsServiceManager.install",
        windows_service_manager_install
    ),
    code!(
        "hermes_cli.service_manager:WindowsServiceManager.is_running",
        windows_service_manager_is_running
    ),
    code!(
        "hermes_cli.service_manager:get_service_manager",
        get_service_manager
    ),
    code!(
        "hermes_cli.service_manager:_profile_from_service",
        profile_from_service
    ),
    code!(
        "hermes_cli.service_manager:_profile_dir_for_gateway_service",
        profile_dir_for_gateway_service
    ),
    code!(
        "hermes_cli.service_manager:_write_gateway_desired_state",
        write_gateway_desired_state
    ),
    code!(
        "hermes_cli.service_manager:register_unregistered_profile_gateway",
        register_unregistered_profile_gateway
    ),
    code!("hermes_cli.service_manager:_s6_run", s6_run),
    code!("hermes_cli.service_manager:s6_service_up", s6_service_up),
    code!(
        "hermes_cli.service_manager:_root_hermes_account",
        root_hermes_account
    ),
    code!("hermes_cli.service_manager:_chown_hermes", chown_hermes),
    code!(
        "hermes_cli.service_manager:_require_root_controlled",
        require_root_controlled
    ),
    code!(
        "hermes_cli.service_manager:_root_staging_dir",
        root_staging_dir
    ),
    code!(
        "hermes_cli.service_manager:_seed_supervise_skeleton",
        seed_supervise_skeleton
    ),
    code!("hermes_cli.service_manager:S6Error.__init__", s6_error_init),
    code!(
        "hermes_cli.service_manager:GatewayNotRegisteredError.__init__",
        gateway_not_registered_error_init
    ),
    code!(
        "hermes_cli.service_manager:S6CommandError.__init__",
        s6_command_error_init
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.__init__",
        s6_service_manager_init
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._s6",
        s6_service_manager_s6
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._service_dir",
        s6_service_manager_service_dir
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._render_run_script",
        s6_service_manager_render_run_script
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._render_finish_script",
        s6_service_manager_render_finish_script
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._render_log_run",
        s6_service_manager_render_log_run
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._run_svc",
        s6_service_manager_run_svc
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.start",
        s6_service_manager_start
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._svstat_fields",
        s6_service_manager_svstat_fields
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager._supervised_pid",
        s6_service_manager_supervised_pid
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.stop",
        s6_service_manager_stop
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.restart",
        s6_service_manager_restart
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.is_running",
        s6_service_manager_is_running
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.supports_runtime_registration",
        s6_service_manager_supports_runtime_registration
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.register_profile_gateway",
        s6_service_manager_register_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.unregister_profile_gateway",
        s6_service_manager_unregister_profile_gateway
    ),
    code!(
        "hermes_cli.service_manager:S6ServiceManager.list_profile_gateways",
        s6_service_manager_list_profile_gateways
    ),
];
