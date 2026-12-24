//! `hermes_cli.gateway_runtime_service` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_service:RuntimeStartError.__init__`
fn runtime_start_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let state = locals.take("state");
        let mut detail = locals.take("detail");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_runtime_service:RuntimeStartError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([reason.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([reason.clone(), state.clone()])).await?;
        world.set(&this, "reason", part_1).await?;
        world.set(&this, "state", part_2).await?;
        if world.is_true(&detail).await? {
            let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
            detail = item(
                world,
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world
                            .call(
                                &world
                                    .call(
                                        &redact_sensitive_text,
                                        "__call__",
                                        Args::new([detail.clone()])
                                            .with("force", Val::Bool(true))
                                            .with("redact_url_credentials", Val::Bool(true)),
                                    )
                                    .await?,
                                "split",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                &slice(world, Val::None, Val::Int(500), Val::None).await?,
            )
            .await?;
        }
        world
            .set(&this, "detail", {
                let first_3 = detail.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            })
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_service:remaining`
fn remaining(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.take("deadline");
        let budget = op(
            world,
            Op::Sub,
            &deadline,
            &call(world, "time:monotonic", Args::default()).await?,
        )
        .await?;
        if ordered(world, &budget, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Err(raised(world, &world.name("builtins:TimeoutError")?).await);
        }
        Ok(budget.clone())
    })
}

/// `hermes_cli.gateway_runtime_service:service_suffix`
fn service_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let account_default_hermes_home = world
            .look_up("hermes_constants:account_default_hermes_home")
            .await?;
        let profile_name_from_home = world
            .look_up("hermes_cli.gateway:_profile_name_from_home")
            .await?;
        let default = world
            .call(
                &world
                    .call(&account_default_hermes_home, "__call__", Args::default())
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        home = world.call(&home, "resolve", Args::default()).await?;
        if equal(world, &home, &default).await? {
            return Ok(text(""));
        }
        let mut root = default.clone();
        if !(world
            .is_true(
                &world
                    .call(&home, "is_relative_to", Args::new([default.clone()]))
                    .await?,
            )
            .await?)
        {
            root = if equal(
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
        }
        if !equal(world, &home, &root).await? {
            let name = world
                .call(
                    &profile_name_from_home,
                    "__call__",
                    Args::new([home.clone(), root.clone()]),
                )
                .await?;
            if world.is_true(&name).await? {
                return Ok(name.clone());
            }
        }
        item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(
                                &call(world, "builtins:str", Args::new([home.clone()])).await?,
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
        .await
    })
}

/// `hermes_cli.gateway_runtime_service:_run`
fn run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let deadline = locals.take("deadline");
        let encoding = locals.take("encoding");
        let executable = locals.take("executable");
        call(
            world,
            "subprocess:run",
            Args::new([argv.clone()])
                .with("executable", executable.clone())
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(!encoding.is_none()))
                .with("encoding", encoding.clone())
                .with(
                    "errors",
                    if world.is_true(&encoding).await? {
                        text("strict")
                    } else {
                        Val::None
                    },
                )
                .with(
                    "creationflags",
                    call(
                        world,
                        "hermes_cli.gateway_runtime_service:windows_hide_flags",
                        Args::default(),
                    )
                    .await?,
                )
                .with(
                    "timeout",
                    call(
                        world,
                        "hermes_cli.gateway_runtime_service:remaining",
                        Args::new([deadline.clone()]),
                    )
                    .await?,
                )
                .with("check", Val::Bool(false)),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_service:_verify_binding`
fn verify_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verify = locals.take("verify");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &verify,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:AttributeError")?,
                    world
                        .look_up("hermes_cli.gateway_runtime_service:ExpatError")
                        .await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let reason = call(world, "builtins:str", Args::new([exc.clone()])).await?;
                    if contains(
                        world,
                        &set(
                            world,
                            vec![
                                text("profile_mismatch"),
                                text("service_account_mismatch"),
                                text("service_disabled"),
                            ],
                        )
                        .await?,
                        &reason,
                    )
                    .await?
                    {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_service:RuntimeStartError",
                                Args::new([reason.clone()]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_service:RuntimeStartError",
                            Args::new([text("service_identity_unverified")]).with(
                                "detail",
                                call(
                                    world,
                                    "hermes_cli.gateway_runtime_service:_unverified_detail",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            ),
                        )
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

/// `hermes_cli.gateway_runtime_service:_unverified_detail`
fn unverified_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), text("check"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" while reading the service definition: ");
                    shown_1 += &shown(world, &exc, ' ', "").await?;
                    Val::from(shown_1)
                }
            }
        })
    })
}

/// `hermes_cli.gateway_runtime_service:_child_failure`
fn child_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let code_ = locals.take("code");
        let output = locals.take("output");
        let first = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_5 = output.clone();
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
                let line = thing_4;
                if !(world
                    .is_true(&world.call(&line, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                found_1 = Some(world.call(&line, "strip", Args::default()).await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text("no output"),
            }
        };
        Ok({
            let mut shown_6 = String::new();
            shown_6 += &shown(
                world,
                &world
                    .call(&text(" "), "join", Args::new([argv.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(" exited ");
            shown_6 += &shown(world, &code_, ' ', "").await?;
            shown_6.push_str(": ");
            shown_6 += &shown(world, &first, ' ', "").await?;
            Val::from(shown_6)
        })
    })
}

/// `hermes_cli.gateway_runtime_service:_exists`
fn exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            world.call(&path, "lstat", Args::default()).await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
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

/// `hermes_cli.gateway_runtime_service:_systemd`
fn systemd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.take("deadline");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let s6_running = world
            .look_up("hermes_cli.service_manager:_s6_running")
            .await?;
        let foreignroot = world
            .look_up("hermes_cli.gateway_runtime_service_identity:ForeignRoot")
            .await?;
        let systemd_identity_properties = world
            .look_up("hermes_cli.gateway_runtime_service_identity:SYSTEMD_IDENTITY_PROPERTIES")
            .await?;
        let verify_systemd = world
            .look_up("hermes_cli.gateway_runtime_service_identity:verify_systemd")
            .await?;
        if world
            .is_true(&world.call(&s6_running, "__call__", Args::default()).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("external_supervisor")]),
                )
                .await?,
            )
            .await);
        }
        let suffix = call(
            world,
            "hermes_cli.gateway_runtime_service:service_suffix",
            Args::new([home.clone()]),
        )
        .await?;
        let unit = {
            let mut shown_1 = String::new();
            shown_1.push_str("hermes-gateway");
            shown_1 += &shown(
                world,
                &if world.is_true(&suffix).await? {
                    op(world, Op::Add, &text("-"), &suffix).await?
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".service");
            Val::from(shown_1)
        };
        let paths = Val::tuple([
            op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_runtime_service:Path")
                                .await?,
                            "home",
                            Args::default(),
                        )
                        .await?,
                    &text(".config/systemd/user"),
                )
                .await?,
                &unit,
            )
            .await?,
            op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:Path",
                    Args::new([text("/etc/systemd/system")]),
                )
                .await?,
                &unit,
            )
            .await?,
        ]);
        let installed = Val::tuple({
            let mut all_2 = Vec::new();
            all_2.extend(world.items(&paths).await?);
            all_2.push(
                op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:Path",
                        Args::new([text("/usr/lib/systemd/system")]),
                    )
                    .await?,
                    &unit,
                )
                .await?,
            );
            all_2.push(
                op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:Path",
                        Args::new([text("/lib/systemd/system")]),
                    )
                    .await?,
                    &unit,
                )
                .await?,
            );
            all_2
        });
        if !({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &installed).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if (world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_service:_exists",
                            Args::new([p.clone()]),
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
        }) {
            return Ok(Val::None);
        }
        let found = list(vec![]);
        let mut exc = Val::None;
        let mut reason = Val::None;
        let mut each_7 = Each::of(world, &Val::tuple([Val::Bool(false), Val::Bool(true)])).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let system = thing_8;
            let command = world
                .call(&gw, "_systemctl_cmd", Args::new([system.clone()]))
                .await?;
            let result = call(
                world,
                "hermes_cli.gateway_runtime_service:_run",
                Args::new([
                    list({
                        let mut all_9 = Vec::new();
                        all_9.extend(world.items(&command).await?);
                        all_9.push(text("show"));
                        all_9.push(unit.clone());
                        all_9.push(text("--no-pager"));
                        all_9.push(text("--all"));
                        all_9.push(
                            op(
                                world,
                                Op::Add,
                                &text("--property=LoadState,ActiveState,SubState,UnitFileState,"),
                                &world
                                    .call(
                                        &text(","),
                                        "join",
                                        Args::new([systemd_identity_properties.clone()]),
                                    )
                                    .await?,
                            )
                            .await?,
                        );
                        all_9
                    }),
                    deadline.clone(),
                ]),
            )
            .await?;
            let props = call(
                world,
                "builtins:dict",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let line = thing_12;
                        if !(contains(world, &line, &text("=")).await?) {
                            continue;
                        }
                        all_10.push(
                            world
                                .call(&line, "split", Args::new([text("="), Val::Int(1)]))
                                .await?,
                        );
                    }
                    all_10
                })]),
            )
            .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:_exists",
                        Args::new([item(
                            world,
                            &paths,
                            &call(world, "builtins:int", Args::new([system.clone()])).await?,
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
                && (world
                    .is_true(&world.get(&result, "returncode").await?)
                    .await?
                    || (equal(
                        world,
                        &world
                            .call(&props, "get", Args::new([text("LoadState")]))
                            .await?,
                        &text("not-found"),
                    )
                    .await?))
            {
                continue;
            }
            if world
                .is_true(&world.get(&result, "returncode").await?)
                .await?
                || (!equal(
                    world,
                    &world
                        .call(&props, "get", Args::new([text("LoadState")]))
                        .await?,
                    &text("loaded"),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_manager_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            if contains(
                world,
                &set(world, vec![text("masked"), text("masked-runtime")]).await?,
                &world
                    .call(&props, "get", Args::new([text("UnitFileState")]))
                    .await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_masked")]),
                    )
                    .await?,
                )
                .await);
            }
            let state = world
                .call(&props, "get", Args::new([text("ActiveState")]))
                .await?;
            if equal(world, &state, &text("deactivating")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_draining"), text("draining")]),
                    )
                    .await?,
                )
                .await);
            }
            if !contains(
                world,
                &set(
                    world,
                    vec![
                        text("inactive"),
                        text("active"),
                        text("activating"),
                        text("reloading"),
                        text("failed"),
                    ],
                )
                .await?,
                &state,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_state_unknown")]),
                    )
                    .await?,
                )
                .await);
            }
            if equal(world, &state, &text("failed")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_failed")]),
                    )
                    .await?,
                )
                .await);
            }
            let environment = call(
                world,
                "hermes_cli.gateway_runtime_service:_run",
                Args::new([
                    list({
                        let mut all_13 = Vec::new();
                        all_13.extend(world.items(&command).await?);
                        all_13.push(text("show-environment"));
                        all_13
                    }),
                    deadline.clone(),
                ]),
            )
            .await?;
            if world
                .is_true(&world.get(&environment, "returncode").await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_identity_unverified")]).with(
                            "detail",
                            call(
                                world,
                                "hermes_cli.gateway_runtime_service:_child_failure",
                                Args::new([
                                    list({
                                        let mut all_14 = Vec::new();
                                        all_14.extend(world.items(&command).await?);
                                        all_14.push(text("show-environment"));
                                        all_14
                                    }),
                                    world.get(&environment, "returncode").await?,
                                    {
                                        let first_15 = world.get(&environment, "stderr").await?;
                                        if world.is_true(&first_15).await? {
                                            first_15
                                        } else {
                                            world.get(&environment, "stdout").await?
                                        }
                                    },
                                ]),
                            )
                            .await?,
                        ),
                    )
                    .await?,
                )
                .await);
            }
            let mut done_16 = block(async {
                world
                    .call(
                        &verify_systemd,
                        "__call__",
                        Args::new([
                            props.clone(),
                            world.get(&environment, "stdout").await?,
                            home.clone(),
                        ])
                        .with("system", system.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_16 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &foreignroot).await? {
                    done_16 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_17, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_17.clone());
                    done_16 = block(async {
                        reason = call(world, "builtins:str", Args::new([exc.clone()])).await?;
                        if contains(
                            world,
                            &set(
                                world,
                                vec![text("profile_mismatch"), text("service_account_mismatch")],
                            )
                            .await?,
                            &reason,
                        )
                        .await?
                        {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                                    Args::new([reason.clone()]),
                                )
                                .await?,
                                &Val::None,
                            )
                            .await);
                        }
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_service:RuntimeStartError",
                                Args::new([text("service_identity_unverified")]).with(
                                    "detail",
                                    call(
                                        world,
                                        "hermes_cli.gateway_runtime_service:_unverified_detail",
                                        Args::new([exc.clone()]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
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
            world
                .call(
                    &found,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_runtime_service:ExistingService",
                        Args::new([
                            text("systemd"),
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([list({
                                    let mut all_18 = Vec::new();
                                    all_18.extend(world.items(&command).await?);
                                    all_18.push(text("--no-ask-password"));
                                    all_18.push(text("start"));
                                    all_18.push(unit.clone());
                                    all_18
                                })]),
                            )
                            .await?,
                            Val::Bool(!equal(world, &state, &text("inactive")).await?),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([found.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("service_scope_conflict"), text("conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok(if world.is_true(&found).await? {
            item(world, &found, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_runtime_service:_s6`
fn s6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let s6servicemanager = world
            .look_up("hermes_cli.service_manager:S6ServiceManager")
            .await?;
        let implied_host_root = world
            .look_up("hermes_cli.gateway_runtime_multiplex:implied_host_root")
            .await?;
        let mut container_home = Val::None;
        let mut done_1 = block(async {
            container_home = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_service:Path",
                                Args::new([text("/run/s6/container_environment/HERMES_HOME")]),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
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
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_service:RuntimeStartError",
                            Args::new([text("service_identity_unverified")]).with("detail", {
                                let mut shown_3 = String::new();
                                shown_3.push_str("cannot read the container's HERMES_HOME: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }),
                        )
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
        if !world.is_true(&container_home).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("service_identity_unverified")])
                        .with("detail", text("the container's HERMES_HOME is empty")),
                )
                .await?,
            )
            .await);
        }
        let root = world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:Path",
                    Args::new([container_home.clone()]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        home = world.call(&home, "resolve", Args::default()).await?;
        if (!equal(world, &home, &root).await?)
            && (!equal(
                world,
                &world.get(&home, "parent").await?,
                &op(world, Op::Div, &root, &text("profiles")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("profile_mismatch")]),
                )
                .await?,
            )
            .await);
        }
        if (!equal(world, &home, &root).await?)
            && (equal(
                world,
                &world
                    .call(&implied_host_root, "__call__", Args::new([home.clone()]))
                    .await?,
                &root,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let profile = if equal(world, &home, &root).await? {
            text("default")
        } else {
            world.get(&home, "name").await?
        };
        let manager = world
            .call(&s6servicemanager, "__call__", Args::default())
            .await?;
        let service_name = {
            let mut shown_4 = String::new();
            shown_4.push_str("gateway-");
            shown_4 += &shown(world, &profile, ' ', "").await?;
            Val::from(shown_4)
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &world.get(&manager, "scandir").await?,
                            &service_name,
                        )
                        .await?,
                        "is_dir",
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
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("service_manager_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.gateway_runtime_service:ExistingService",
            Args::new([
                text("s6"),
                Val::tuple([service_name.clone()]),
                world
                    .call(&manager, "is_running", Args::new([service_name.clone()]))
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_service:_launchd`
fn launchd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.take("deadline");
        let pwd = world.look_up("pwd").await?;
        let suffix = call(
            world,
            "hermes_cli.gateway_runtime_service:service_suffix",
            Args::new([home.clone()]),
        )
        .await?;
        let label = {
            let mut shown_1 = String::new();
            shown_1.push_str("ai.hermes.gateway");
            shown_1 += &shown(
                world,
                &if world.is_true(&suffix).await? {
                    op(world, Op::Add, &text("-"), &suffix).await?
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let account = world
            .call(
                &pwd,
                "getpwuid",
                Args::new([call(world, "os:getuid", Args::default()).await?]),
            )
            .await?;
        let account_home = call(
            world,
            "hermes_cli.gateway_runtime_service:Path",
            Args::new([world.get(&account, "pw_dir").await?]),
        )
        .await?;
        let plist = op(
            world,
            Op::Div,
            &op(world, Op::Div, &account_home, &text("Library/LaunchAgents")).await?,
            &{
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &label, ' ', "").await?;
                shown_2.push_str(".plist");
                Val::from(shown_2)
            },
        )
        .await?;
        let verify_launchd_loaded = world
            .look_up("hermes_cli.gateway_runtime_service_identity:verify_launchd_loaded")
            .await?;
        let verify_launchd_plist = world
            .look_up("hermes_cli.gateway_runtime_service_identity:verify_launchd_plist")
            .await?;
        let read_definition = world
            .look_up("hermes_cli.gateway_runtime_service_identity:read_definition")
            .await?;
        let installed = call(
            world,
            "hermes_cli.gateway_runtime_service:_exists",
            Args::new([plist.clone()]),
        )
        .await?;
        let domains = list(vec![
            {
                let mut shown_3 = String::new();
                shown_3.push_str("gui/");
                shown_3 += &shown(
                    world,
                    &call(world, "os:getuid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            },
            {
                let mut shown_4 = String::new();
                shown_4.push_str("user/");
                shown_4 += &shown(
                    world,
                    &call(world, "os:getuid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            },
        ]);
        let found = list(vec![]);
        let loaded = list(vec![]);
        let hosting = list(vec![]);
        let mut each_5 = Each::of(world, &domains).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let domain = thing_6;
            let result = call(
                world,
                "hermes_cli.gateway_runtime_service:_run",
                Args::new([
                    list(vec![text("launchctl"), text("print"), {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &domain, ' ', "").await?;
                        shown_7.push_str("/");
                        shown_7 += &shown(world, &label, ' ', "").await?;
                        Val::from(shown_7)
                    }]),
                    deadline.clone(),
                ]),
            )
            .await?;
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(125),
            )
            .await?
            {
                world
                    .call(&hosting, "append", Args::new([domain.clone()]))
                    .await?;
            }
            if equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                world
                    .call(
                        &loaded,
                        "append",
                        Args::new([world.get(&result, "stdout").await?]),
                    )
                    .await?;
                world
                    .call(
                        &found,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.gateway_runtime_service:ExistingService",
                            Args::new([
                                text("launchd"),
                                Val::tuple([text("launchctl"), text("kickstart"), {
                                    let mut shown_8 = String::new();
                                    shown_8 += &shown(world, &domain, ' ', "").await?;
                                    shown_8.push_str("/");
                                    shown_8 += &shown(world, &label, ' ', "").await?;
                                    Val::from(shown_8)
                                }]),
                                Val::Bool(
                                    contains(
                                        world,
                                        &world.get(&result, "stdout").await?,
                                        &text("state = running"),
                                    )
                                    .await?,
                                ),
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                continue;
            }
            if !contains(
                world,
                &set(world, vec![Val::Int(113), Val::Int(125)]).await?,
                &world.get(&result, "returncode").await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_manager_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([found.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("service_scope_conflict"), text("conflict")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&found).await? {
            call(
                world,
                "hermes_cli.gateway_runtime_service:_verify_binding",
                Args::new([
                    verify_launchd_loaded.clone(),
                    item(world, &loaded, &Val::Int(0)).await?,
                    home.clone(),
                ])
                .with("uid", call(world, "os:getuid", Args::default()).await?)
                .with("username", world.get(&account, "pw_name").await?),
            )
            .await?;
            return item(world, &found, &Val::Int(0)).await;
        }
        if world.is_true(&installed).await? {
            let definition = call(
                world,
                "hermes_cli.gateway_runtime_service:_verify_binding",
                Args::new([
                    world.look_up("plistlib:loads").await?,
                    world
                        .call(&read_definition, "__call__", Args::new([plist.clone()]))
                        .await?,
                ]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_runtime_service:_verify_binding",
                Args::new([
                    verify_launchd_plist.clone(),
                    definition.clone(),
                    label.clone(),
                    home.clone(),
                ]),
            )
            .await?;
            return call(
                world,
                "hermes_cli.gateway_runtime_service:ExistingService",
                Args::new([
                    text("launchd"),
                    Val::tuple([
                        text("launchctl"),
                        text("bootstrap"),
                        item(
                            world,
                            &{
                                let first_9 = hosting.clone();
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    item(
                                        world,
                                        &domains,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?
                                }
                            },
                            &Val::Int(0),
                        )
                        .await?,
                        call(world, "builtins:str", Args::new([plist.clone()])).await?,
                    ]),
                ]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_service:_windows_task_name`
fn windows_task_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let suffix = call(
            world,
            "hermes_cli.gateway_runtime_service:service_suffix",
            Args::new([home.clone()]),
        )
        .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Hermes_Gateway");
            shown_1 += &shown(
                world,
                &if world.is_true(&suffix).await? {
                    op(world, Op::Add, &text("_"), &suffix).await?
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.gateway_runtime_service:refresh_ready_owner_launcher`
fn refresh_ready_owner_launcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let observed = locals.take("observed");
        if (!equal(world, &world.get(&observed, "state").await?, &text("ready")).await?)
            || (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
        {
            return Ok(Val::None);
        }
        let control_home_for = world
            .look_up("hermes_cli.gateway_runtime:control_home_for")
            .await?;
        let refresh_dead_launcher = world
            .look_up("hermes_cli.gateway_windows_store:refresh_dead_launcher")
            .await?;
        let owner = world
            .call(
                &control_home_for,
                "__call__",
                Args::new([home.clone(), world.get(&observed, "endpoint").await?]),
            )
            .await?;
        world
            .call(
                &refresh_dead_launcher,
                "__call__",
                Args::new([
                    owner.clone(),
                    call(
                        world,
                        "hermes_cli.gateway_runtime_service:_windows_task_name",
                        Args::new([owner.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_service:_windows`
fn windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.shared("deadline");
        let decode_schtasks_output = Shared::of(
            world
                .look_up("hermes_cli.gateway_windows:_decode_schtasks_output")
                .await?,
        );
        let launcher_blocked = world
            .look_up("hermes_cli.gateway_windows_store:launcher_blocked")
            .await?;
        let refresh_dead_launcher = world
            .look_up("hermes_cli.gateway_windows_store:refresh_dead_launcher")
            .await?;
        let name = call(
            world,
            "hermes_cli.gateway_runtime_service:_windows_task_name",
            Args::new([home.clone()]),
        )
        .await?;
        world
            .call(
                &refresh_dead_launcher,
                "__call__",
                Args::new([home.clone(), name.clone()]),
            )
            .await?;
        let query = world.closure(
            "hermes_cli.gateway_runtime_service:_windows.<locals>.query",
            &[],
            windows_query,
            vec![
                Param {
                    name: "refusal",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "argv",
                    kind: "*",
                    default: None,
                },
                Param {
                    name: "executable",
                    kind: "=",
                    default: Some(Val::None),
                },
            ],
            &[
                ("_decode_schtasks_output", &decode_schtasks_output),
                ("deadline", &deadline),
            ],
        );
        let rows = call(
            world,
            "csv:reader",
            Args::new([call(
                world,
                "io:StringIO",
                Args::new([world
                    .call(
                        &query,
                        "__call__",
                        Args::new([
                            text("service_manager_unavailable"),
                            text("schtasks.exe"),
                            text("/Query"),
                            text("/FO"),
                            text("CSV"),
                            text("/NH"),
                        ]),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await?;
        if {
            let mut found_8 = false;
            let mut each_10 = Each::of(world, &rows).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let row = thing_11;
                if ((equal(
                    world,
                    &call(world, "builtins:len", Args::new([row.clone()])).await?,
                    &Val::Int(3),
                )
                .await?)
                    && (equal(
                        world,
                        &world
                            .call(
                                &item(world, &row, &Val::Int(0)).await?,
                                "lstrip",
                                Args::new([text("\\")]),
                            )
                            .await?,
                        &name,
                    )
                    .await?))
                {
                    found_8 = true;
                    break 'search_9;
                }
            }
            found_8
        } {
            let logononlytask = world
                .look_up("hermes_cli.gateway_runtime_service_identity:LogonOnlyTask")
                .await?;
            let verify_windows_task = world
                .look_up("hermes_cli.gateway_runtime_service_identity:verify_windows_task")
                .await?;
            let unverified = text("service_identity_unverified");
            let definition = world
                .call(
                    &query,
                    "__call__",
                    Args::new([
                        unverified.clone(),
                        text("schtasks.exe"),
                        text("/Query"),
                        text("/TN"),
                        name.clone(),
                        text("/XML"),
                    ]),
                )
                .await?;
            let accounts = call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "csv:reader",
                    Args::new([call(
                        world,
                        "io:StringIO",
                        Args::new([world
                            .call(
                                &query,
                                "__call__",
                                Args::new([
                                    unverified.clone(),
                                    text("whoami.exe"),
                                    text("/USER"),
                                    text("/FO"),
                                    text("CSV"),
                                    text("/NH"),
                                ])
                                .with(
                                    "executable",
                                    call(
                                        world,
                                        "hermes_cli.gateway_runtime_service:system_tool",
                                        Args::new([text("whoami.exe")]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            if (!equal(
                world,
                &call(world, "builtins:len", Args::new([accounts.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([item(world, &accounts, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &Val::Int(2),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_service:RuntimeStartError",
                        Args::new([text("service_identity_unverified")]).with("detail", {
                            let mut shown_1 = String::new();
                            shown_1.push_str("whoami.exe /USER printed ");
                            shown_1 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([accounts.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(" row(s) of ");
                            shown_1 += &shown(
                                world,
                                &list({
                                    let mut all_2 = Vec::new();
                                    let mut each_3 = Each::of(world, &accounts).await?;
                                    while let Some(thing_4) = each_3.next(world).await? {
                                        let row = thing_4;
                                        all_2.push(
                                            call(world, "builtins:len", Args::new([row.clone()]))
                                                .await?,
                                        );
                                    }
                                    all_2
                                }),
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(" field(s), expected one account and SID");
                            Val::from(shown_1)
                        }),
                    )
                    .await?,
                )
                .await);
            }
            let mut done_5 = block(async {
                call(
                    world,
                    "hermes_cli.gateway_runtime_service:_verify_binding",
                    Args::new([
                        verify_windows_task.clone(),
                        definition.clone(),
                        home.clone(),
                    ])
                    .all(&item(world, &accounts, &Val::Int(0)).await?, world)
                    .await?
                    .with("task_name", name.clone()),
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
                    &world
                        .look_up("hermes_cli.gateway_runtime_service:RuntimeStartError")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_6.clone());
                    done_5 = block(async {
if !equal(world, &world.get(&exc, "reason").await?, &text("service_disabled")).await? {
return Err(error_6.clone());
}
return Err(raised_from(world, &call(world, "hermes_cli.gateway_runtime_service:RuntimeStartError", Args::new([text("service_disabled")]).with("detail", { let mut shown_7 = String::new();
shown_7.push_str("The Scheduled Task \"");
shown_7 += &shown(world, &name, ' ', "").await?;
shown_7.push_str("\" that starts this gateway is disabled. Enable it in Task Scheduler or run: schtasks /Change /TN \"");
shown_7 += &shown(world, &name, ' ', "").await?;
shown_7.push_str("\" /ENABLE  (or `hermes gateway install` to register it again).");
Val::from(shown_7) })).await?, &Val::None).await);
}).await;
                } else if takes(world, &error_6, &logononlytask).await? {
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
            if world
                .is_true(
                    &world
                        .call(
                            &launcher_blocked,
                            "__call__",
                            Args::new([home.clone(), name.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            return call(
                world,
                "hermes_cli.gateway_runtime_service:ExistingService",
                Args::new([
                    text("windows"),
                    Val::tuple([
                        text("schtasks.exe"),
                        text("/Run"),
                        text("/TN"),
                        name.clone(),
                    ]),
                ]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_service:_windows.<locals>.query`
fn windows_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let refusal = locals.take("refusal");
        let argv = locals.take("argv");
        let executable = locals.take("executable");
        let decode_schtasks_output = locals.shared("_decode_schtasks_output");
        let deadline = locals.shared("deadline");
        let result = call(
            world,
            "hermes_cli.gateway_runtime_service:_run",
            Args::new([
                call(world, "builtins:list", Args::new([argv.clone()])).await?,
                deadline.get(),
            ])
            .with("encoding", Val::None)
            .with("executable", executable.clone()),
        )
        .await?;
        if world
            .is_true(&world.get(&result, "returncode").await?)
            .await?
        {
            let output = world
                .call(
                    &decode_schtasks_output.get(),
                    "__call__",
                    Args::new([{
                        let first_2 = world.get(&result, "stderr").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 = world.get(&result, "stdout").await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    Val::from(Vec::new())
                                }
                            }
                        }
                    }]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([refusal.clone()]).with(
                        "detail",
                        call(
                            world,
                            "hermes_cli.gateway_runtime_service:_child_failure",
                            Args::new([
                                argv.clone(),
                                world.get(&result, "returncode").await?,
                                output.clone(),
                            ]),
                        )
                        .await?,
                    ),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &decode_schtasks_output.get(),
                "__call__",
                Args::new([{
                    let first_3 = world.get(&result, "stdout").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::from(Vec::new())
                    }
                }]),
            )
            .await
    })
}

/// `hermes_cli.gateway_runtime_service:_no_supervisor`
fn no_supervisor(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.gateway_runtime_service:discover_existing_gateway_service`
fn discover_existing_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.take("deadline");
        let s6_running = world
            .look_up("hermes_cli.service_manager:_s6_running")
            .await?;
        let backend = if world
            .is_true(&world.call(&s6_running, "__call__", Args::default()).await?)
            .await?
        {
            world
                .look_up("hermes_cli.gateway_runtime_service:_s6")
                .await?
        } else {
            world
                .call(
                    &{
                        let new_1 = NewDict::default();
                        new_1.put(
                            text("linux"),
                            world
                                .look_up("hermes_cli.gateway_runtime_service:_systemd")
                                .await?,
                        );
                        new_1.put(
                            text("darwin"),
                            world
                                .look_up("hermes_cli.gateway_runtime_service:_launchd")
                                .await?,
                        );
                        new_1.put(
                            text("win32"),
                            world
                                .look_up("hermes_cli.gateway_runtime_service:_windows")
                                .await?,
                        );
                        new_1.put(
                            text("android"),
                            world
                                .look_up("hermes_cli.gateway_runtime_service:_no_supervisor")
                                .await?,
                        );
                        new_1.done()
                    },
                    "get",
                    Args::new([world.look_up("sys:platform").await?]),
                )
                .await?
        };
        if backend.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("unsupported_supervisor_platform")]),
                )
                .await?,
            )
            .await);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &backend,
                        "__call__",
                        Args::new([home.clone(), deadline.clone()]),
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
                    return Err(raised_from(
                        world,
                        &world.name("builtins:TimeoutError")?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_service:RuntimeStartError",
                            Args::new([text("service_manager_unavailable")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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

/// `hermes_cli.gateway_runtime_service:start_existing_gateway_service`
fn start_existing_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        let deadline = locals.take("deadline");
        if world
            .is_true(&world.get(&service, "running").await?)
            .await?
        {
            return Ok(Val::None);
        }
        let mut exc = Val::None;
        if equal(world, &world.get(&service, "backend").await?, &text("s6")).await? {
            let s6servicemanager = world
                .look_up("hermes_cli.service_manager:S6ServiceManager")
                .await?;
            let mut done_1 = block(async {
                world
                    .call(
                        &world
                            .call(&s6servicemanager, "__call__", Args::default())
                            .await?,
                        "start",
                        Args::new([item(
                            world,
                            &world.get(&service, "start_argv").await?,
                            &Val::Int(0),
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
                    &world.look_up("subprocess:TimeoutExpired").await?,
                )
                .await?
                {
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &world.name("builtins:TimeoutError")?,
                            &Val::None,
                        )
                        .await);
                    })
                    .await;
                } else if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:RuntimeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_service:RuntimeStartError",
                                Args::new([text("service_start_failed")]),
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
            return Ok(Val::None);
        }
        let mut result = Val::None;
        let mut done_3 = block(async {
            result = call(
                world,
                "hermes_cli.gateway_runtime_service:_run",
                Args::new([world.get(&service, "start_argv").await?, deadline.clone()])
                    .with("encoding", Val::None),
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
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &world.name("builtins:TimeoutError")?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_service:RuntimeStartError",
                            Args::new([text("service_start_failed")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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
            .is_true(&world.get(&result, "returncode").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_service:RuntimeStartError",
                    Args::new([text("service_start_failed")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime_service:RuntimeStartError.__init__",
        runtime_start_error_init
    ),
    code!("hermes_cli.gateway_runtime_service:remaining", remaining),
    code!(
        "hermes_cli.gateway_runtime_service:service_suffix",
        service_suffix
    ),
    code!("hermes_cli.gateway_runtime_service:_run", run),
    code!(
        "hermes_cli.gateway_runtime_service:_verify_binding",
        verify_binding
    ),
    code!(
        "hermes_cli.gateway_runtime_service:_unverified_detail",
        unverified_detail
    ),
    code!(
        "hermes_cli.gateway_runtime_service:_child_failure",
        child_failure
    ),
    code!("hermes_cli.gateway_runtime_service:_exists", exists),
    code!("hermes_cli.gateway_runtime_service:_systemd", systemd),
    code!("hermes_cli.gateway_runtime_service:_s6", s6),
    code!("hermes_cli.gateway_runtime_service:_launchd", launchd),
    code!(
        "hermes_cli.gateway_runtime_service:_windows_task_name",
        windows_task_name
    ),
    code!(
        "hermes_cli.gateway_runtime_service:refresh_ready_owner_launcher",
        refresh_ready_owner_launcher
    ),
    code!("hermes_cli.gateway_runtime_service:_windows", windows),
    code!(
        "hermes_cli.gateway_runtime_service:_no_supervisor",
        no_supervisor
    ),
    code!(
        "hermes_cli.gateway_runtime_service:discover_existing_gateway_service",
        discover_existing_gateway_service
    ),
    code!(
        "hermes_cli.gateway_runtime_service:start_existing_gateway_service",
        start_existing_gateway_service
    ),
];
