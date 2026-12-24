//! `hermes_cli.gateway_runtime_replace` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_replace:_install_root`
fn install_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway_runtime_replace:Path",
                    Args::new([world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.gateway_runtime_replace:_identify`
fn identify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let query_identify = world
            .look_up("hermes_cli.gateway_runtime_discovery:query_identify")
            .await?;
        let multiplexer_root_for = world
            .look_up("hermes_cli.gateway_runtime_multiplex:multiplexer_root_for")
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                home.clone(),
                world
                    .call(&multiplexer_root_for, "__call__", Args::new([home.clone()]))
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let control = thing_2;
            if control.is_none() {
                continue;
            }
            let mut done_3 = block(async {
                return Ok(Flow::Return(Val::tuple([
                    control.clone(),
                    world
                        .call(
                            &query_identify,
                            "__call__",
                            Args::new([control.clone()]).with("timeout", timeout.clone()),
                        )
                        .await?,
                ])));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:FileNotFoundError")?,
                        world.name("builtins:ConnectionRefusedError")?,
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_replace:_same`
fn same(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway_runtime_replace:Path",
                                        Args::new([a.clone()]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.call(&b, "resolve", Args::default()).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_replace:_within_install`
fn within_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let root = locals.take("root");
        home = world.call(&home, "resolve", Args::default()).await?;
        Ok(Val::Bool(
            (equal(world, &home, &root).await?)
                || (equal(
                    world,
                    &world.get(&home, "parent").await?,
                    &op(world, Op::Div, &root, &text("profiles")).await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.gateway_runtime_replace:_verified_owner`
fn verified_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let control = locals.take("control");
        let payload = locals.take("payload");
        let gateway_kind = world.look_up("gateway.status:_GATEWAY_KIND").await?;
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let start_time_fingerprints_match = world
            .look_up("gateway.status:start_time_fingerprints_match")
            .await?;
        let protocol = world
            .call(&payload, "get", Args::new([text("runtime_protocol")]))
            .await?;
        if (is_same(
            &call(world, "builtins:type", Args::new([protocol.clone()])).await?,
            &world.name("builtins:int")?,
        )) && (ordered(world, &protocol, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
        {
            return Ok(text("owner_newer"));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_runtime_replace:_within_install",
                    Args::new([
                        control.clone(),
                        call(
                            world,
                            "hermes_cli.gateway_runtime_replace:_install_root",
                            Args::default(),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_replace:_same",
                        Args::new([
                            world
                                .call(&payload, "get", Args::new([text("hermes_home")]))
                                .await?,
                            control.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(text("foreign_install"));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&payload, "get", Args::new([text("pid")]))
                    .await?,
                world
                    .call(&payload, "get", Args::new([text("start_time")]))
                    .await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let recorded = part_2;
        if (!equal(
            world,
            &world
                .call(&payload, "get", Args::new([text("kind")]))
                .await?,
            &gateway_kind,
        )
        .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([pid.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            || (ordered(world, &pid, &Val::Int(1), std::cmp::Ordering::is_le).await?)
            || (contains(
                world,
                &set(
                    world,
                    vec![
                        call(world, "os:getpid", Args::default()).await?,
                        call(world, "os:getppid", Args::default()).await?,
                    ],
                )
                .await?,
                &pid,
            )
            .await?)
            || recorded.is_none()
            || !(world
                .is_true(
                    &world
                        .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(text("owner_unverified"));
        }
        let current = world
            .call(
                &get_process_start_time,
                "__call__",
                Args::new([pid.clone()]),
            )
            .await?;
        let mut done_3 = block(async {
            if current.is_none()
                || !(world
                    .is_true(
                        &world
                            .call(
                                &start_time_fingerprints_match,
                                "__call__",
                                Args::new([recorded.clone(), current.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(text("owner_unverified")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(text("owner_unverified")));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([pid.clone(), current.clone()]))
    })
}

/// `hermes_cli.gateway_runtime_replace:_write_planned_stop`
fn write_planned_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let control = locals.take("control");
        let pid = locals.take("pid");
        let start_time = locals.take("start_time");
        let planned_stop_marker_filename = world
            .look_up("gateway.status:_PLANNED_STOP_MARKER_FILENAME")
            .await?;
        let utc_now_iso = world.look_up("gateway.status:_utc_now_iso").await?;
        let write_marker = world.look_up("gateway.status:_write_marker").await?;
        world
            .call(
                &write_marker,
                "__call__",
                Args::new([
                    op(world, Op::Div, &control, &planned_stop_marker_filename).await?,
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("target_pid"), pid.clone());
                        new_1.put(text("target_start_time"), start_time.clone());
                        new_1.put(
                            text("stopper_pid"),
                            call(world, "os:getpid", Args::default()).await?,
                        );
                        new_1.put(
                            text("written_at"),
                            world
                                .call(&utc_now_iso, "__call__", Args::default())
                                .await?,
                        );
                        new_1.done()
                    },
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_replace:_wait_gone`
fn wait_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let seconds = locals.take("seconds");
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let end = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &call(
                world,
                "builtins:max",
                Args::new([seconds.clone(), Val::Float(0.0)]),
            )
            .await?,
        )
        .await?;
        while world
            .is_true(
                &world
                    .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                    .await?,
            )
            .await?
        {
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &end,
                std::cmp::Ordering::is_ge,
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

/// `hermes_cli.gateway_runtime_replace:sessions_only_owner_replaceable`
fn sessions_only_owner_replaceable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let pid = locals.take("pid");
        let running_gateway_is_sessions_only = world
            .look_up("gateway.run_sessions_only:running_gateway_is_sessions_only")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let target = if !home.is_none() {
            call(
                world,
                "hermes_cli.gateway_runtime_replace:Path",
                Args::new([home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.gateway_runtime_replace:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &running_gateway_is_sessions_only,
                        "__call__",
                        Args::new([target.clone(), pid.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let owner_has_live_work = world
            .look_up("hermes_cli.gateway_runtime:_owner_has_live_work")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &owner_has_live_work,
                        "__call__",
                        Args::new([target.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            call(world, "builtins:print", Args::new([text("ℹ The dashboard's sessions-only gateway has live work (a chat turn or a job), so it was left running. Start the full gateway once that work ends, or end it first: hermes gateway stop")])).await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_runtime_replace:retire_sessions_only_owner`
fn retire_sessions_only_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let pid = locals.take("pid");
        let seconds = locals.take("seconds");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let target = if !home.is_none() {
            call(
                world,
                "hermes_cli.gateway_runtime_replace:Path",
                Args::new([home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.gateway_runtime_replace:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_runtime_replace:sessions_only_owner_replaceable",
                    Args::new([target.clone(), pid.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "↻ Replacing the dashboard's sessions-only gateway with the full gateway",
            )]),
        )
        .await?;
        Ok(Val::Bool(
            call(
                world,
                "hermes_cli.gateway_runtime_replace:replace_incompatible_owner",
                Args::new([target.clone()]).with(
                    "deadline",
                    op(
                        world,
                        Op::Add,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &seconds,
                    )
                    .await?,
                ),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `hermes_cli.gateway_runtime_replace:replace_incompatible_owner`
fn replace_incompatible_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deadline = locals.take("deadline");
        let terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
        let budget = op(
            world,
            Op::Sub,
            &deadline,
            &call(world, "time:monotonic", Args::default()).await?,
        )
        .await?;
        if ordered(world, &budget, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(text("owner_unreachable"));
        }
        let mut found = Val::None;
        let mut done_1 = block(async {
            found = call(
                world,
                "hermes_cli.gateway_runtime_replace:_identify",
                Args::new([home.clone()]).with(
                    "timeout",
                    call(
                        world,
                        "builtins:min",
                        Args::new([Val::Float(2.0), budget.clone()]),
                    )
                    .await?,
                ),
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
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("owner_unreachable")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if found.is_none() {
            return Ok(Val::None);
        }
        let [part_3, part_4] = unpack(world, &found).await?;
        let control = part_3;
        let payload = part_4;
        let verdict = call(
            world,
            "hermes_cli.gateway_runtime_replace:_verified_owner",
            Args::new([control.clone(), payload.clone()]),
        )
        .await?;
        if world
            .is_instance(&verdict, &world.name("builtins:str")?)
            .await?
        {
            return Ok(verdict.clone());
        }
        let [part_5, part_6] = unpack(world, &verdict).await?;
        let pid = part_5;
        let start_time = part_6;
        call(
            world,
            "hermes_cli.gateway_runtime_replace:_write_planned_stop",
            Args::new([control.clone(), pid.clone(), start_time.clone()]),
        )
        .await?;
        let graceful = call(
            world,
            "builtins:min",
            Args::new([
                world
                    .look_up("hermes_cli.gateway_runtime_replace:_GRACEFUL_STOP_SECONDS")
                    .await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        op(
                            world,
                            Op::Sub,
                            &op(
                                world,
                                Op::Sub,
                                &deadline,
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                            &world
                                .look_up("hermes_cli.gateway_runtime_replace:_FORCED_STOP_SECONDS")
                                .await?,
                        )
                        .await?,
                        Val::Float(1.0),
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut done_7 = block(async {
            if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                world
                    .call(
                        &terminate_pid,
                        "__call__",
                        Args::new([pid.clone()]).with("expected_start_time", start_time.clone()),
                    )
                    .await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_replace:_wait_gone",
                        Args::new([pid.clone(), graceful.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &terminate_pid,
                    "__call__",
                    Args::new([pid.clone()])
                        .with("force", Val::Bool(true))
                        .with("expected_start_time", start_time.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ProcessLookupError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_7 = block(async {
                    return Ok(Flow::Return(
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.gateway_runtime_replace:_wait_gone",
                                    Args::new([pid.clone(), Val::Int(0)]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            text("owner_did_not_exit")
                        } else {
                            Val::None
                        },
                    ));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_replace:_wait_gone",
                        Args::new([
                            pid.clone(),
                            world
                                .look_up("hermes_cli.gateway_runtime_replace:_FORCED_STOP_SECONDS")
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                text("owner_did_not_exit")
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime_replace:_install_root",
        install_root
    ),
    code!("hermes_cli.gateway_runtime_replace:_identify", identify),
    code!("hermes_cli.gateway_runtime_replace:_same", same),
    code!(
        "hermes_cli.gateway_runtime_replace:_within_install",
        within_install
    ),
    code!(
        "hermes_cli.gateway_runtime_replace:_verified_owner",
        verified_owner
    ),
    code!(
        "hermes_cli.gateway_runtime_replace:_write_planned_stop",
        write_planned_stop
    ),
    code!("hermes_cli.gateway_runtime_replace:_wait_gone", wait_gone),
    code!(
        "hermes_cli.gateway_runtime_replace:sessions_only_owner_replaceable",
        sessions_only_owner_replaceable
    ),
    code!(
        "hermes_cli.gateway_runtime_replace:retire_sessions_only_owner",
        retire_sessions_only_owner
    ),
    code!(
        "hermes_cli.gateway_runtime_replace:replace_incompatible_owner",
        replace_incompatible_owner
    ),
];
