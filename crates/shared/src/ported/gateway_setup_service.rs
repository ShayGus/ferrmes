//! `hermes_cli.gateway_setup_service` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_setup_service:record_service_choice`
fn record_service_choice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let choice = locals.take("choice");
        let config = locals.take("config");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let save_config = world.look_up("hermes_cli.config:save_config").await?;
        if !contains(
            world,
            &set(world, vec![text("install"), text("decline")]).await?,
            &choice,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("service_install_choice must be install or decline")]),
                )
                .await?,
            )
            .await);
        }
        let mut user = Val::None;
        if world
            .is_true(&{
                user = world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway_setup_service:gateway_service_owner")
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
                    let mut shown_1 = String::new();
                    shown_1.push_str("Gateway service choice not saved: this home belongs to ");
                    shown_1 += &shown(world, &user, ' ', "").await?;
                    shown_1.push_str(".");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        let current = world
            .call(&load_config, "__call__", Args::default())
            .await?;
        let new_2 = choice.clone();
        put_item(
            world,
            &world
                .call(
                    &current,
                    "setdefault",
                    Args::new([text("gateway"), NewDict::default().done()]),
                )
                .await?,
            &text("service_install_choice"),
            new_2,
        )
        .await?;
        world
            .call(&save_config, "__call__", Args::new([current.clone()]))
            .await?;
        if !config.is_none() {
            let new_3 = choice.clone();
            put_item(
                world,
                &world
                    .call(
                        &config,
                        "setdefault",
                        Args::new([text("gateway"), NewDict::default().done()]),
                    )
                    .await?,
                &text("service_install_choice"),
                new_3,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_setup_service:wants_service_install`
fn wants_service_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interactive = locals.take("interactive");
        let install = locals.take("install");
        let config = locals.take("config");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let prompt_yes_no = world.look_up("hermes_cli.gateway:prompt_yes_no").await?;
        if world.is_true(&install).await? {
            return Ok(Val::Bool(true));
        }
        if !world.is_true(&interactive).await?
            || !(world
                .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let choice = world
            .call(
                &world
                    .call(
                        &if !config.is_none() {
                            config.clone()
                        } else {
                            world
                                .call(&load_config, "__call__", Args::default())
                                .await?
                        },
                        "get",
                        Args::new([text("gateway"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("service_install_choice")]),
            )
            .await?;
        if choice.is_none() {
            if world
                .is_true(
                    &world
                        .call(
                            &prompt_yes_no,
                            "__call__",
                            Args::new([
                                world
                                    .look_up(
                                        "hermes_cli.gateway_setup_service:SERVICE_INSTALL_QUESTION",
                                    )
                                    .await?,
                                Val::Bool(true),
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
            call(
                world,
                "hermes_cli.gateway_setup_service:record_service_choice",
                Args::new([text("decline"), config.clone()]),
            )
            .await?;
        }
        Ok(Val::Bool(equal(world, &choice, &text("install")).await?))
    })
}

/// `hermes_cli.gateway_setup_service:_probe_login_enabled`
fn probe_login_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = locals.take("gw");
        let backend = locals.take("backend");
        let system = locals.take("system");
        let warning = locals.take("warning");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_setup_service:service_enabled",
                    Args::new([backend.clone()]).with("system", system.clone()),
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
                    .look_up("hermes_cli.gateway_setup_service:_PROBE_ERRORS")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_setup_service:logger")
                                .await?,
                            "debug",
                            Args::new([text("start-at-login probe failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "print_warning",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(world, &warning, ' ', "").await?;
                                shown_3.push_str(" (");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                shown_3.push_str(")");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?;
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

/// `hermes_cli.gateway_setup_service:with_service_choice`
fn with_service_choice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_gateway = locals.shared("cmd_gateway");
        let run = world
            .call(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.gateway_setup_service:gateway_service_owner")
                            .await?,
                        "service_operation",
                        Args::default(),
                    )
                    .await?,
                "__call__",
                Args::new([world.closure(
                    "hermes_cli.gateway_setup_service:with_service_choice.<locals>.run",
                    &[],
                    with_service_choice_run,
                    vec![Param {
                        name: "args",
                        kind: "",
                        default: None,
                    }],
                    &[("cmd_gateway", &cmd_gateway)],
                )]),
            )
            .await?;
        Ok(run.clone())
    })
}

/// `hermes_cli.gateway_setup_service:with_service_choice.<locals>.run`
fn with_service_choice_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cmd_gateway = locals.shared("cmd_gateway");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let is_managed = world.look_up("hermes_cli.config:is_managed").await?;
        let managed_error = world.look_up("hermes_cli.config:managed_error").await?;
        let decline = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("decline"), Val::Bool(false)]),
        )
        .await?;
        let mut backend = Val::None;
        let mut still_on = Val::None;
        if world.is_true(&decline).await?
            && (equal(
                world,
                &world.get(&args_, "gateway_command").await?,
                &text("install"),
            )
            .await?)
        {
            if world
                .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &managed_error,
                        "__call__",
                        Args::new([text("configure gateway service")]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            call(
                world,
                "hermes_cli.gateway_setup_service:record_service_choice",
                Args::new([text("decline")]),
            )
            .await?;
            backend = if world
                .is_true(
                    &world
                        .call(&gw, "_service_mgmt_blocked", Args::default())
                        .await?,
                )
                .await?
            {
                Val::None
            } else {
                world.call(&gw, "_service_backend", Args::default()).await?
            };
            still_on = if !backend.is_none() {
                call(world, "hermes_cli.gateway_setup_service:_probe_login_enabled", Args::new([gw.clone(), backend.clone()]).with("warning", text("Gateway service choice saved as declined, but could not confirm whether an existing login service is still enabled"))).await?
            } else {
                Val::Bool(false)
            };
            if matches!(still_on.clone(), Val::Bool(true)) {
                call(world, "builtins:print", Args::new([text("✓ Gateway service choice saved as declined; your existing login service stays on (turn it off with: hermes gateway uninstall --keep-running).")])).await?;
            } else if matches!(still_on.clone(), Val::Bool(false)) {
                call(
                    world,
                    "builtins:print",
                    Args::new([text(
                        "✓ Gateway service declined. Install it any time: hermes gateway install",
                    )]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        let keep_running = {
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world.get(&args_, "gateway_command").await?,
                    &text("uninstall"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("keep_running"), Val::Bool(false)]),
                )
                .await?
            } else {
                first_1
            }
        };
        let mut target_system = Val::None;
        if world.is_true(&keep_running).await? {
            if world
                .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &managed_error,
                        "__call__",
                        Args::new([text("uninstall gateway service")]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            call(
                world,
                "hermes_cli.gateway_setup_service:disable_login_service",
                Args::new([args_.clone()]),
            )
            .await?;
        } else {
            if world.is_true(&decline).await?
                && (equal(
                    world,
                    &world.get(&args_, "gateway_command").await?,
                    &text("uninstall"),
                )
                .await?)
                && !(world
                    .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
                    .await?)
            {
                backend = if world
                    .is_true(
                        &world
                            .call(&gw, "_service_mgmt_blocked", Args::default())
                            .await?,
                    )
                    .await?
                {
                    Val::None
                } else {
                    world.call(&gw, "_service_backend", Args::default()).await?
                };
                if equal(world, &backend, &text("systemd")).await? {
                    target_system = world
                        .call(
                            &gw,
                            "_select_systemd_scope",
                            Args::new([call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), text("system"), Val::Bool(false)]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            world
                .call(&cmd_gateway.get(), "__call__", Args::new([args_.clone()]))
                .await?;
        }
        if world.is_true(&decline).await?
            && !(world
                .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
                .await?)
        {
            if (equal(
                world,
                &world.get(&args_, "gateway_command").await?,
                &text("uninstall"),
            )
            .await?)
                && !world.is_true(&keep_running).await?
            {
                backend = if world
                    .is_true(
                        &world
                            .call(&gw, "_service_mgmt_blocked", Args::default())
                            .await?,
                    )
                    .await?
                {
                    Val::None
                } else {
                    world.call(&gw, "_service_backend", Args::default()).await?
                };
                still_on = call(
                    world,
                    "hermes_cli.gateway_setup_service:_probe_login_enabled",
                    Args::new([gw.clone(), backend.clone()])
                        .with("system", target_system.clone())
                        .with(
                            "warning",
                            text("Could not confirm start-at-login state after uninstall"),
                        ),
                )
                .await?;
                if matches!(still_on.clone(), Val::Bool(true)) {
                    world.call(&gw, "print_error", Args::new([text("Start at login is still on; the gateway service choice was not saved.")])).await?;
                    return Err(raised(
                        world,
                        &call(world, "builtins:SystemExit", Args::new([Val::Int(1)])).await?,
                    )
                    .await);
                }
            }
            call(
                world,
                "hermes_cli.gateway_setup_service:record_service_choice",
                Args::new([text("decline")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_setup_service:disable_login_service`
fn disable_login_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let gw = world.look_up("hermes_cli.gateway").await?;
        world
            .call(
                &gw,
                "_refuse_from_inside_gateway",
                Args::new([
                    text("uninstall"),
                    text("the gateway from modifying its own service"),
                ]),
            )
            .await?;
        let backend = if world
            .is_true(
                &world
                    .call(&gw, "_service_mgmt_blocked", Args::default())
                    .await?,
            )
            .await?
        {
            Val::None
        } else {
            world.call(&gw, "_service_backend", Args::default()).await?
        };
        let mut still_on = Val::Bool(false);
        let probe_warning = text("Could not confirm start-at-login state after disabling");
        if equal(world, &backend, &text("systemd")).await? {
            let system = world
                .call(
                    &gw,
                    "_systemd_scope_preamble",
                    Args::new([
                        text("uninstall"),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("system"), Val::Bool(false)]),
                        )
                        .await?,
                    ])
                    .with("require_installed", Val::Bool(false)),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &gw,
                                    "get_systemd_unit_path",
                                    Args::default().with("system", system.clone()),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &gw,
                                "_systemd_unit_belongs_to_current_home",
                                Args::new([system.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(world, "builtins:SystemExit", Args::new([Val::Int(1)])).await?,
                    )
                    .await);
                }
                world
                    .call(
                        &gw,
                        "_run_systemctl",
                        Args::new([list(vec![
                            text("disable"),
                            world.call(&gw, "get_service_name", Args::default()).await?,
                        ])])
                        .with("system", system.clone())
                        .with("check", Val::Bool(false))
                        .with("timeout", Val::Int(30)),
                    )
                    .await?;
            }
            still_on = call(
                world,
                "hermes_cli.gateway_setup_service:_probe_login_enabled",
                Args::new([gw.clone(), backend.clone()])
                    .with("system", system.clone())
                    .with("warning", probe_warning.clone()),
            )
            .await?;
        } else if equal(world, &backend, &text("launchd")).await? {
            world
                .call(
                    &world.get(&gw, "gateway_service_owner").await?,
                    "refuse_foreign_launchd_plist",
                    Args::new([text("uninstall")]),
                )
                .await?;
            world
                .call(
                    &world
                        .call(&gw, "get_launchd_plist_path", Args::default())
                        .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            still_on = call(
                world,
                "hermes_cli.gateway_setup_service:_probe_login_enabled",
                Args::new([gw.clone(), backend.clone()]).with("warning", probe_warning.clone()),
            )
            .await?;
        } else if equal(world, &backend, &text("windows")).await? {
            if matches!(
                world
                    .call(
                        &world.call(&gw, "_gw_windows", Args::default()).await?,
                        "uninstall",
                        Args::default()
                    )
                    .await?,
                Val::Bool(false)
            ) {
                still_on = Val::Bool(true);
            } else {
                still_on = call(
                    world,
                    "hermes_cli.gateway_setup_service:_probe_login_enabled",
                    Args::new([gw.clone(), backend.clone()]).with("warning", probe_warning.clone()),
                )
                .await?;
            }
        }
        if matches!(still_on.clone(), Val::Bool(true)) {
            world
                .call(
                    &gw,
                    "print_error",
                    Args::new([text(
                        "Could not turn off start at login; the gateway service is still enabled.",
                    )]),
                )
                .await?;
            return Err(raised(
                world,
                &call(world, "builtins:SystemExit", Args::new([Val::Int(1)])).await?,
            )
            .await);
        }
        if matches!(still_on.clone(), Val::Bool(false)) {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "✓ Start at login is off. A running gateway keeps running until it stops.",
                )]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_setup_service:_systemd_unit_enabled`
fn systemd_unit_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = locals.take("gw");
        let system = locals.take("system");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &gw,
                                "get_systemd_unit_path",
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
        if !world
            .call(
                &world.get(&gw, "gateway_service_owner").await?,
                "foreign_systemd_unit_home",
                Args::new([system.clone()]),
            )
            .await?
            .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let result = world
            .call(
                &gw,
                "_run_systemctl",
                Args::new([list(vec![
                    text("is-enabled"),
                    world.call(&gw, "get_service_name", Args::default()).await?,
                ])])
                .with("system", system.clone())
                .with("check", Val::Bool(false))
                .with("timeout", Val::Int(10))
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace")),
            )
            .await?;
        if equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let state = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_5 = world.get(&result, "stdout").await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        },
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ln = thing_4;
                if !(world
                    .is_true(&world.call(&ln, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                found_1 = Some(
                    world
                        .call(
                            &world.call(&ln, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                );
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text(""),
            }
        };
        if contains(
            world,
            &world
                .look_up("hermes_cli.gateway_setup_service:_SYSTEMD_DISABLED_STATES")
                .await?,
            &state,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let detail = {
            let first_7 = world
                .call(
                    &{
                        let first_9 = world.get(&result, "stderr").await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            {
                                let first_8 = world.get(&result, "stdout").await?;
                                if world.is_true(&first_8).await? {
                                    first_8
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
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str("exit status ");
                    shown_6 +=
                        &shown(world, &world.get(&result, "returncode").await?, ' ', "").await?;
                    Val::from(shown_6)
                }
            }
        };
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("systemctl is-enabled failed: ");
                    shown_10 += &shown(world, &detail, ' ', "").await?;
                    Val::from(shown_10)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.gateway_setup_service:_launchd_login_enabled`
fn launchd_login_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = locals.take("gw");
        let os = world.look_up("os").await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&gw, "get_launchd_plist_path", Args::default())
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
        let domain = {
            let mut shown_1 = String::new();
            shown_1.push_str("gui/");
            shown_1 += &shown(
                world,
                &world.call(&os, "getuid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let result = call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                text("launchctl"),
                text("print-disabled"),
                domain.clone(),
            ])])
            .with("capture_output", Val::Bool(true))
            .with("text", Val::Bool(true))
            .with("encoding", text("utf-8"))
            .with("errors", text("replace"))
            .with("timeout", Val::Int(10))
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
            let detail = {
                let first_3 = world
                    .call(
                        &{
                            let first_5 = world.get(&result, "stderr").await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                {
                                    let first_4 = world.get(&result, "stdout").await?;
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
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("exit status ");
                        shown_2 += &shown(world, &world.get(&result, "returncode").await?, ' ', "")
                            .await?;
                        Val::from(shown_2)
                    }
                }
            };
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("launchctl print-disabled failed: ");
                        shown_6 += &shown(world, &detail, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let label = {
            let mut shown_7 = String::new();
            shown_7.push_str("\"");
            shown_7 += &shown(
                world,
                &world
                    .call(&gw, "get_launchd_label", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str("\"");
            Val::from(shown_7)
        };
        let line = {
            let mut found_8 = None;
            let mut each_10 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_12 = world.get(&result, "stdout").await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("")
                            }
                        },
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let ln = thing_11;
                if !(contains(world, &ln, &label).await?) {
                    continue;
                }
                found_8 = Some(ln.clone());
                break 'search_9;
            }
            match found_8 {
                Some(found_8) => found_8,
                None => text(""),
            }
        };
        Ok(Val::Bool(
            !((contains(world, &line, &text("=> disabled")).await?)
                || (contains(world, &line, &text("=> true")).await?)),
        ))
    })
}

/// `hermes_cli.gateway_setup_service:service_enabled`
fn service_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let system = locals.take("system");
        let gw = world.look_up("hermes_cli.gateway").await?;
        if equal(world, &backend, &text("systemd")).await? {
            let scopes = if system.is_none() {
                Val::tuple([Val::Bool(false), Val::Bool(true)])
            } else {
                Val::tuple([call(world, "builtins:bool", Args::new([system.clone()])).await?])
            };
            return Ok(Val::Bool({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &scopes).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let scope = thing_4;
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.gateway_setup_service:_systemd_unit_enabled",
                                Args::new([gw.clone(), scope.clone()]),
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
        if equal(world, &backend, &text("launchd")).await? {
            return call(
                world,
                "hermes_cli.gateway_setup_service:_launchd_login_enabled",
                Args::new([gw.clone()]),
            )
            .await;
        }
        if equal(world, &backend, &text("windows")).await? {
            return call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world.call(&gw, "_gw_windows", Args::default()).await?,
                        "is_installed",
                        Args::default(),
                    )
                    .await?]),
            )
            .await;
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_setup_service:ensure_gateway_service`
fn ensure_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let context = locals.take("context");
        let interactive = locals.take("interactive");
        let install = locals.take("install");
        let config = locals.take("config");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let is_container = world.look_up("hermes_constants:is_container").await?;
        if world
            .is_true(
                &world
                    .call(&is_container, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            world.call(&gw, "print_info", Args::new([text("Run hermes gateway run as the container main process; use a Docker restart policy for persistence.")])).await?;
            return Ok(Val::Bool(false));
        }
        let supports_systemd = world
            .call(&gw, "supports_systemd_services", Args::default())
            .await?;
        if !(world.is_true(&supports_systemd).await?
            || world
                .is_true(&world.call(&gw, "is_macos", Args::default()).await?)
                .await?
            || world
                .is_true(&world.call(&gw, "is_windows", Args::default()).await?)
                .await?)
        {
            world
                .call(
                    &gw,
                    "print_info",
                    Args::new([text(
                        "No supported service manager found. Run: hermes gateway run",
                    )]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
if world.is_true(&world.call(&gw, "_is_service_running", Args::default()).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
if world.is_true(&world.call(&gw, "_served_profile_needs_no_service", Args::default()).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
if !(world.is_true(&world.call(&gw, "_is_service_installed", Args::default()).await?).await?) {
if (equal(world, &context, &text("import")).await?) || !(world.is_true(&call(world, "hermes_cli.gateway_setup_service:wants_service_install", Args::default().with("interactive", interactive.clone()).with("install", install.clone()).with("config", config.clone())).await?).await?) {
world.call(&gw, "print_info", Args::new([text("No service installed. Run: hermes gateway run")])).await?;
world.call(&gw, "print_info", Args::new([world.look_up("hermes_cli.gateway_setup_service:_NO_SERVICE_NOTE").await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&supports_systemd).await? && world.is_true(&world.call(&gw, "has_conflicting_systemd_units", Args::default()).await?).await? {
world.call(&gw, "print_systemd_scope_conflict_warning", Args::default()).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&supports_systemd).await? {
world.call(&gw, "systemd_install", Args::default().with("force", Val::Bool(false)).with("non_interactive", Val::Bool(true))).await?;
} else if world.is_true(&world.call(&gw, "is_macos", Args::default()).await?).await? {
world.call(&gw, "launchd_install", Args::default().with("force", Val::Bool(false))).await?;
}
else {
world.call(&world.call(&gw, "_gw_windows", Args::default()).await?, "install", Args::default().with("force", Val::Bool(false)).with("start_now", Val::Bool(true)).with("start_on_login", Val::Bool(true)).with("offer_elevation", Val::Bool(false))).await?;
}
if !(world.is_true(&world.call(&gw, "_is_service_installed", Args::default()).await?).await?) {
world.call(&gw, "print_warning", Args::new([text("Gateway service install did not complete. Retry: hermes gateway install")])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.gateway_setup_service:record_service_choice", Args::new([text("install"), config.clone()])).await?;
}
if world.is_true(&supports_systemd).await? {
world.call(&gw, "systemd_start", Args::default()).await?;
} else if world.is_true(&world.call(&gw, "is_macos", Args::default()).await?).await? {
world.call(&gw, "launchd_start", Args::default()).await?;
}
else {
world.call(&world.call(&gw, "_gw_windows", Args::default()).await?, "start", Args::default()).await?;
}
world.call(&gw, "print_success", Args::new([text("Hermes is running in the background (routines and phone connections).")])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.get(&gw, "UserSystemdUnavailableError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &gw,
                            "print_warning",
                            Args::new([text(
                                "Could not reach user systemd to start the gateway service:",
                            )]),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "_print_indented",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                world.get(&gw, "print_info").await?,
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world.get(&gw, "SystemScopeRequiresRootError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &gw,
                            "print_warning",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Gateway service needs root for this scope: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "_print_system_scope_remediation",
                            Args::new([text("start")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:SystemExit")?).await? {
                done_1 = block(async {
world.call(&gw, "print_warning", Args::new([text("Gateway service install did not complete. Retry: hermes gateway install")])).await?;
Ok(Flow::Next)
}).await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_setup_service:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway service setup failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "print_warning",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Gateway service setup failed: ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "print_info",
                            Args::new([text("You can retry manually: hermes gateway install")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_setup_service:record_installed_choice`
fn record_installed_choice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let args_ = locals.take("args");
        let gw = world.look_up("hermes_cli.gateway").await?;
        if backend.is_none()
            || !(world
                .is_true(
                    &world
                        .call(&gw, "_is_service_installed", Args::default())
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("start_on_login"), Val::None])
            )
            .await?,
            Val::Bool(true)
        ) {
            let system = if equal(world, &backend, &text("systemd")).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("system"), Val::Bool(false)]),
                    )
                    .await?]),
                )
                .await?
            } else {
                Val::None
            };
            let enabled = call(world, "hermes_cli.gateway_setup_service:_probe_login_enabled", Args::new([gw.clone(), backend.clone()]).with("system", system.clone()).with("warning", text("Could not confirm start-at-login state; gateway service choice was not recorded"))).await?;
            if !matches!(enabled.clone(), Val::Bool(true)) {
                return Ok(Val::None);
            }
        }
        call(
            world,
            "hermes_cli.gateway_setup_service:record_service_choice",
            Args::new([text("install")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_setup_service:_expand_choice_from_dotenv`
fn expand_choice_from_dotenv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let os = Shared::of(world.look_up("os").await?);
        let re = world.look_up("re").await?;
        let get_env_path = world.look_up("hermes_cli.config:get_env_path").await?;
        let gw_cfg = world
            .call(&raw, "get", Args::new([text("gateway")]))
            .await?;
        if !(world
            .is_instance(&gw_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(raw.clone());
        }
        let val = world
            .call(&gw_cfg, "get", Args::new([text("service_install_choice")]))
            .await?;
        if !(world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?)
            || (!contains(world, &val, &text("${")).await?)
        {
            return Ok(raw.clone());
        }
        let env_path = world
            .call(&get_env_path, "__call__", Args::default())
            .await?;
        let dotenv_map = Shared::of(Val::None);
        let mut done_1 = block(async {
            let resolve_home_dotenv = world
                .look_up("hermes_cli.env_loader:resolve_home_dotenv")
                .await?;
            dotenv_map.set(
                world
                    .call(
                        &resolve_home_dotenv,
                        "__call__",
                        Args::new([world.get(&env_path, "parent").await?]),
                    )
                    .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    dotenv_map.set(NewDict::default().done());
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let expanded = world.call(&re, "sub", Args::new([text("\\$\\{([A-Za-z_][A-Za-z0-9_]*)\\}"), world.closure("hermes_cli.gateway_setup_service:_expand_choice_from_dotenv.<locals>.<lambda>", &[], expand_choice_from_dotenv_lambda, vec![Param { name: "m", kind: "", default: None }], &[("dotenv_map", &dotenv_map), ("os", &os)]), val.clone()])).await?;
        if equal(world, &expanded, &val).await? {
            return Ok(raw.clone());
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.all(&raw, world).await?;
            new_3.put(text("gateway"), {
                let new_4 = NewDict::default();
                new_4.all(&gw_cfg, world).await?;
                new_4.put(text("service_install_choice"), expanded.clone());
                new_4.done()
            });
            new_3.done()
        })
    })
}

/// `hermes_cli.gateway_setup_service:_expand_choice_from_dotenv.<locals>.<lambda>`
fn expand_choice_from_dotenv_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let dotenv_map = locals.shared("dotenv_map");
        let os = locals.shared("os");
        Ok(world
            .call(
                &world.get(&os.get(), "environ").await?,
                "get",
                Args::new([
                    world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                    world
                        .call(
                            &dotenv_map.get(),
                            "get",
                            Args::new([
                                world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?)
    })
}

/// `hermes_cli.gateway_setup_service:_recorded_choice`
fn recorded_choice(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expand_env_vars = world.look_up("hermes_cli.config:_expand_env_vars").await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let read_config_doc = world
            .look_up("hermes_cli.config_backend:read_config_doc")
            .await?;
        let apply_managed_overlay = world
            .look_up("hermes_cli.managed_scope:apply_managed_overlay")
            .await?;
        let path = world
            .call(&get_config_path, "__call__", Args::default())
            .await?;
        let raw = if world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(&read_config_doc, "__call__", Args::new([path.clone()]))
                .await?
        } else {
            NewDict::default().done()
        };
        let base = if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
        {
            call(
                world,
                "hermes_cli.gateway_setup_service:_expand_choice_from_dotenv",
                Args::new([raw.clone()]),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let data = world
            .call(
                &apply_managed_overlay,
                "__call__",
                Args::new([world
                    .call(&expand_env_vars, "__call__", Args::new([base.clone()]))
                    .await?]),
            )
            .await?;
        let gateway_cfg = world
            .call(&data, "get", Args::new([text("gateway")]))
            .await?;
        Ok(
            if world
                .is_instance(&gateway_cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &gateway_cfg,
                        "get",
                        Args::new([text("service_install_choice")]),
                    )
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_setup_service:_requests_install_options`
fn requests_install_options(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        Ok({
            let first_5 = Val::Bool({
                let mut found_6 = false;
                let mut each_8 = Each::of(
                    world,
                    &Val::tuple([text("start_now"), text("start_on_login")]),
                )
                .await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let k = thing_9;
                    if !call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), k.clone(), Val::None]),
                    )
                    .await?
                    .is_none()
                    {
                        found_6 = true;
                        break 'search_7;
                    }
                }
                found_6
            });
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &Val::tuple([
                            text("system"),
                            text("run_as_user"),
                            text("force"),
                            text("force_unit_path"),
                        ]),
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([args_.clone(), k.clone(), Val::Bool(false)]),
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
                })
            }
        })
    })
}

/// `hermes_cli.gateway_setup_service:install_after_setup`
fn install_after_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let is_container = world.look_up("hermes_constants:is_container").await?;
        let mut choice = Val::None;
        let mut done_1 = block(async {
            choice = call(
                world,
                "hermes_cli.gateway_setup_service:_recorded_choice",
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
                            &world
                                .look_up("hermes_cli.gateway_setup_service:logger")
                                .await?,
                            "debug",
                            Args::new([text(
                                "service choice read failed during install --if-missing",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "print_warning",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Could not read saved gateway service choice (");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                shown_3.push_str("); skipping automatic install");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if equal(world, &choice, &text("decline")).await? {
            world.call(&gw, "print_info", Args::new([text("Gateway service skipped (declined in setup). Install it any time: hermes gateway install")])).await?;
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&gw, "_is_service_installed", Args::default())
                    .await?,
            )
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("start_on_login"), Val::None]),
                    )
                    .await?,
                )
                .await?
            {
                let enabled = call(world, "hermes_cli.gateway_setup_service:_probe_login_enabled", Args::new([gw.clone(), world.call(&gw, "_service_backend", Args::default()).await?]).with("warning", text("Could not confirm start-at-login state; leaving the installed gateway service as-is"))).await?;
                if matches!(enabled.clone(), Val::Bool(false)) {
                    return Ok(Val::Bool(true));
                }
                if enabled.is_none() {
                    return Ok(Val::Bool(false));
                }
            }
            call(
                world,
                "builtins:print",
                Args::new([text("✓ Gateway service already installed")]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_setup_service:_requests_install_options",
                    Args::new([args_.clone()]),
                )
                .await?,
            )
            .await?
        {
            let unavailable = call(
                world,
                "hermes_cli.gateway_setup_service:service_unavailable_reason",
                Args::default(),
            )
            .await?;
            if !unavailable.is_none() {
                world
                    .call(
                        &gw,
                        "print_info",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("Gateway service not installed (");
                            shown_4 += &shown(world, &unavailable, ' ', "").await?;
                            shown_4.push_str("). Run in the foreground: hermes gateway run");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_setup_service:ensure_gateway_service",
                    Args::default()
                        .with("context", text("setup"))
                        .with("interactive", Val::Bool(true)),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let attempted = {
            let first_6 = call(world, "sys:stdin.isatty", Args::default()).await?;
            if world.is_true(&first_6).await? {
                {
                    let first_5 = Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(&is_container, "__call__", Args::default())
                                    .await?,
                            )
                            .await?),
                    );
                    if world.is_true(&first_5).await? {
                        Val::Bool(
                            !world
                                .call(&gw, "_service_backend", Args::default())
                                .await?
                                .is_none(),
                        )
                    } else {
                        first_5
                    }
                }
            } else {
                first_6
            }
        };
        if world.is_true(&attempted).await?
            && (!equal(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_setup_service:_recorded_choice",
                    Args::default(),
                )
                .await?,
                &text("decline"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:SystemExit", Args::new([Val::Int(1)])).await?,
            )
            .await);
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_setup_service:service_unavailable_reason`
fn service_unavailable_reason(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = world.look_up("hermes_cli.gateway").await?;
        let is_managed = world.look_up("hermes_cli.config:is_managed").await?;
        let is_container = world.look_up("hermes_constants:is_container").await?;
        if world
            .is_true(
                &world
                    .call(&is_container, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(text("container"));
        }
        if world
            .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
            .await?
        {
            return Ok(text("managed"));
        }
        if world
            .is_true(
                &world
                    .call(&gw, "_service_mgmt_blocked", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(text("termux"));
        }
        let backend = world.call(&gw, "_service_backend", Args::default()).await?;
        if backend.is_none() {
            return Ok(text("unsupported"));
        }
        if equal(world, &backend, &text("windows")).await? {
            let mut aliasunavailable = Val::None;
            let mut done_1 = block(async {
                aliasunavailable = world
                    .look_up("hermes_cli.gateway_windows_store:AliasUnavailable")
                    .await?;
                let python = world
                    .look_up("hermes_cli.gateway_windows_store:_python")
                    .await?;
                let is_packaged_program = world
                    .look_up("hermes_cli.gateway_windows_store:is_packaged_program")
                    .await?;
                let logon_program = world
                    .look_up("hermes_cli.gateway_windows_store:logon_program")
                    .await?;
                let python_2 = world.call(&python, "__call__", Args::default()).await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &is_packaged_program,
                                "__call__",
                                Args::new([python_2.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(&logon_program, "__call__", Args::new([python_2.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &aliasunavailable).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(text("alias_unavailable")));
                    })
                    .await;
                } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.gateway_setup_service:logger")
                                    .await?,
                                "debug",
                                Args::new([text("Store alias probe failed")])
                                    .with("exc_info", error_2.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_setup_service:service_status`
fn service_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = world.look_up("hermes_cli.gateway").await?;
        let is_managed = world.look_up("hermes_cli.config:is_managed").await?;
        let reason = call(
            world,
            "hermes_cli.gateway_setup_service:service_unavailable_reason",
            Args::default(),
        )
        .await?;
        let backend = world.call(&gw, "_service_backend", Args::default()).await?;
        let installed = {
            let first_1 = Val::Bool(!backend.is_none());
            if world.is_true(&first_1).await? {
                world
                    .call(&gw, "_is_service_installed", Args::default())
                    .await?
            } else {
                first_1
            }
        };
        let enabled = {
            let first_2 = installed.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "hermes_cli.gateway_setup_service:service_enabled",
                    Args::new([backend.clone()]),
                )
                .await?
            } else {
                first_2
            }
        };
        let choice = call(
            world,
            "hermes_cli.gateway_setup_service:_recorded_choice",
            Args::default(),
        )
        .await?;
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("available"), Val::Bool(reason.is_none()));
            new_3.put(text("backend"), backend.clone());
            new_3.put(
                text("installed"),
                call(world, "builtins:bool", Args::new([installed.clone()])).await?,
            );
            new_3.put(
                text("enabled"),
                call(world, "builtins:bool", Args::new([enabled.clone()])).await?,
            );
            new_3.put(
                text("choice"),
                if contains(
                    world,
                    &Val::tuple([text("install"), text("decline")]),
                    &choice,
                )
                .await?
                {
                    choice.clone()
                } else {
                    Val::None
                },
            );
            new_3.put(
                text("managed"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.call(&is_managed, "__call__", Args::default()).await?]),
                )
                .await?,
            );
            new_3.put(text("reason"), reason.clone());
            new_3.done()
        })
    })
}

/// `hermes_cli.gateway_setup_service:_wizard_install_service`
fn wizard_install_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let ensure_gateway_runtime = world
            .look_up("hermes_cli.gateway_runtime:ensure_gateway_runtime")
            .await?;
        if !(world
            .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let start_now = world
            .call(
                &gw,
                "prompt_yes_no",
                Args::new([text("  Start the gateway now?"), Val::Bool(true)]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_setup_service:wants_service_install",
                    Args::default().with("interactive", Val::Bool(true)),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &gw,
                    "print_info",
                    Args::new([world
                        .look_up("hermes_cli.gateway_setup_service:_NO_SERVICE_NOTE")
                        .await?]),
                )
                .await?;
            if world.is_true(&start_now).await? {
                let result = world
                    .call(
                        &ensure_gateway_runtime,
                        "__call__",
                        Args::new([world.call(&gw, "get_hermes_home", Args::default()).await?])
                            .with("timeout", Val::Float(5.0)),
                    )
                    .await?;
                if equal(world, &world.get(&result, "state").await?, &text("ready")).await? {
                    world
                        .call(
                            &gw,
                            "print_success",
                            Args::new([text("Gateway runtime ready; no service was installed.")]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &gw,
                            "print_info",
                            Args::new([{
                                let mut shown_1 = String::new();
                                shown_1.push_str("Gateway runtime: ");
                                shown_1 +=
                                    &shown(world, &world.get(&result, "state").await?, ' ', "")
                                        .await?;
                                shown_1.push_str(" (");
                                shown_1 += &shown(
                                    world,
                                    &{
                                        let first_2 = world.get(&result, "reason_code").await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            text("pending")
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_1.push_str("). Check: hermes gateway status");
                                Val::from(shown_1)
                            }]),
                        )
                        .await?;
                }
            } else {
                world
                    .call(
                        &gw,
                        "print_info",
                        Args::new([text(
                            "Run later: hermes gateway run. Install later: hermes gateway install",
                        )]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
let [part_4, part_5] = unpack(world, &Val::tuple([Val::None, Val::Bool(true)])).await?;
let mut scope = part_4;
let mut did_install = part_5;
if equal(world, &backend, &text("systemd")).await? {
let [part_6, part_7] = unpack(world, &world.call(&gw, "install_linux_gateway_from_setup", Args::default().with("force", Val::Bool(false)).with("enable_on_startup", Val::Bool(true))).await?).await?;
scope = part_6;
did_install = part_7;
} else if equal(world, &backend, &text("launchd")).await? {
world.call(&gw, "launchd_install", Args::default().with("force", Val::Bool(false))).await?;
}
else {
world.call(&world.call(&gw, "_gw_windows", Args::default()).await?, "install", Args::default().with("force", Val::Bool(false)).with("start_now", start_now.clone()).with("start_on_login", Val::Bool(true))).await?;
}
if !world.is_true(&did_install).await? || !(world.is_true(&world.call(&gw, "_is_service_installed", Args::default()).await?).await?) {
world.call(&gw, "print_warning", Args::new([text("Gateway service install did not complete. Retry: hermes gateway install")])).await?;
return Ok(Flow::Return(Val::None));
}
call(world, "hermes_cli.gateway_setup_service:record_service_choice", Args::new([text("install")])).await?;
if world.is_true(&start_now).await? && (!equal(world, &backend, &text("windows")).await?) {
world.call(&gw, "_setup_service_action", Args::new([text("start")]).with("failed_label", text("Start failed")).with("system", Val::Bool(equal(world, &scope, &text("system")).await?))).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.look_up("subprocess:CalledProcessError").await?,
                    world.name("builtins:SystemExit")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_8.clone());
                done_3 = block(async {
                    world
                        .call(
                            &gw,
                            "print_error",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("Install failed: ");
                                shown_9 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &gw,
                            "print_info",
                            Args::new([text("You can try manually: hermes gateway install")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_setup_service:record_service_choice",
        record_service_choice
    ),
    code!(
        "hermes_cli.gateway_setup_service:wants_service_install",
        wants_service_install
    ),
    code!(
        "hermes_cli.gateway_setup_service:_probe_login_enabled",
        probe_login_enabled
    ),
    code!(
        "hermes_cli.gateway_setup_service:with_service_choice",
        with_service_choice
    ),
    code!(
        "hermes_cli.gateway_setup_service:disable_login_service",
        disable_login_service
    ),
    code!(
        "hermes_cli.gateway_setup_service:_systemd_unit_enabled",
        systemd_unit_enabled
    ),
    code!(
        "hermes_cli.gateway_setup_service:_launchd_login_enabled",
        launchd_login_enabled
    ),
    code!(
        "hermes_cli.gateway_setup_service:service_enabled",
        service_enabled
    ),
    code!(
        "hermes_cli.gateway_setup_service:ensure_gateway_service",
        ensure_gateway_service
    ),
    code!(
        "hermes_cli.gateway_setup_service:record_installed_choice",
        record_installed_choice
    ),
    code!(
        "hermes_cli.gateway_setup_service:_expand_choice_from_dotenv",
        expand_choice_from_dotenv
    ),
    code!(
        "hermes_cli.gateway_setup_service:_recorded_choice",
        recorded_choice
    ),
    code!(
        "hermes_cli.gateway_setup_service:_requests_install_options",
        requests_install_options
    ),
    code!(
        "hermes_cli.gateway_setup_service:install_after_setup",
        install_after_setup
    ),
    code!(
        "hermes_cli.gateway_setup_service:service_unavailable_reason",
        service_unavailable_reason
    ),
    code!(
        "hermes_cli.gateway_setup_service:service_status",
        service_status
    ),
    code!(
        "hermes_cli.gateway_setup_service:_wizard_install_service",
        wizard_install_service
    ),
];
