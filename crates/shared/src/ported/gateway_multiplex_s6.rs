//! `hermes_cli.gateway_multiplex_s6` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_multiplex_s6:fold_named_slot_intent`
fn fold_named_slot_intent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_prior_state = locals.take("default_prior_state");
        let named_states = locals.take("named_states");
        let folded = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &named_states).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let name = part_4;
                        let prior = part_5;
                        if !(contains(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_multiplex_s6:AUTOSTART_STATES")
                                .await?,
                            &prior,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_1.push(name.clone());
                    }
                    all_1
                })]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_multiplex_s6:FoldDecision",
            Args::default()
                .with("folded", folded.clone())
                .with("root_should_start", {
                    let first_6 = Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up("hermes_cli.gateway_multiplex_s6:AUTOSTART_STATES")
                                .await?,
                            &default_prior_state,
                        )
                        .await?,
                    );
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        call(world, "builtins:bool", Args::new([folded.clone()])).await?
                    }
                }),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_s6:named_slot_name`
fn named_slot_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let s6_service_prefix = world
            .look_up("hermes_cli.service_manager:S6_SERVICE_PREFIX")
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &s6_service_prefix, ' ', "").await?;
            shown_1 += &shown(world, &profile, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.gateway_multiplex_s6:running_named_slots`
fn running_named_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles = locals.take("profiles");
        let mut manager = locals.take("manager");
        manager = {
            let first_1 = manager.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_multiplex_s6:_manager",
                    Args::default(),
                )
                .await?
            }
        };
        let up = list(vec![]);
        let mut each_2 = Each::of(world, &profiles).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let profile = thing_3;
            if equal(world, &profile, &text("default")).await? {
                continue;
            }
            let mut done_4 = block(async {
                if world
                    .is_true(
                        &world
                            .call(
                                &manager,
                                "is_running",
                                Args::new([call(
                                    world,
                                    "hermes_cli.gateway_multiplex_s6:named_slot_name",
                                    Args::new([profile.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(&up, "append", Args::new([profile.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    done_4 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.gateway_multiplex_s6:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("could not probe s6 slot for %s"),
                                    profile.clone(),
                                ])
                                .with("exc_info", error_5.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(up.clone())
    })
}

/// `hermes_cli.gateway_multiplex_s6:slot_is_up`
fn slot_is_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let manager = locals.take("manager");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "hermes_cli.gateway_multiplex_s6:running_named_slots",
                Args::new([list(vec![profile.clone()]), manager.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_s6:park_named_slot`
fn park_named_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let mut manager = locals.take("manager");
        manager = {
            let first_1 = manager.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_multiplex_s6:_manager",
                    Args::default(),
                )
                .await?
            }
        };
        let slot = call(
            world,
            "hermes_cli.gateway_multiplex_s6:named_slot_name",
            Args::new([profile.clone()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&manager, "is_running", Args::new([slot.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(&manager, "stop", Args::new([slot.clone()]))
                .await?;
            call(
                world,
                "hermes_cli.gateway_multiplex_s6:_wait_down",
                Args::new([op(
                    world,
                    Op::Div,
                    &world.get(&manager, "scandir").await?,
                    &slot,
                )
                .await?]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.gateway_multiplex_s6:_set_down_marker",
            Args::new([op(
                world,
                Op::Div,
                &world.get(&manager, "scandir").await?,
                &slot,
            )
            .await?])
            .with("down", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_multiplex_s6:_set_down_marker`
fn set_down_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service_dir = locals.take("service_dir");
        let down = locals.take("down");
        let root_hermes_account = world
            .look_up("hermes_cli.service_manager:_root_hermes_account")
            .await?;
        let slot_fd = call(
            world,
            "os:open",
            Args::new([
                service_dir.clone(),
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_RDONLY").await?,
                        &world.look_up("os:O_DIRECTORY").await?,
                    )
                    .await?,
                    &world.look_up("os:O_NOFOLLOW").await?,
                )
                .await?,
            ]),
        )
        .await?;
        let done_1 = block(async {
            if !world.is_true(&down).await? {
                let mut done_2 = block(async {
                    call(
                        world,
                        "os:unlink",
                        Args::new([text("down")]).with("dir_fd", slot_fd.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                        done_2 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(Val::None));
            }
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
                &world.look_up("os:O_NOFOLLOW").await?,
            )
            .await?;
            let mut fd = Val::None;
            let mut done_4 = block(async {
                fd = call(
                    world,
                    "os:open",
                    Args::new([text("down"), flags.clone(), Val::Int(420)])
                        .with("dir_fd", slot_fd.clone()),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:FileExistsError")?).await? {
                    done_4 = block(async {
                        let mut done_6 = block(async {
                            call(
                                world,
                                "os:stat",
                                Args::new([text("down")]).with("dir_fd", slot_fd.clone()),
                            )
                            .await?;
                            return Ok(Flow::Return(Val::None));
                        })
                        .await;
                        if let Err(error_7) = &done_6 {
                            let error_7 = error_7.clone();
                            if takes(world, &error_7, &world.name("builtins:FileNotFoundError")?)
                                .await?
                            {
                                done_6 = block(async { Ok(Flow::Next) }).await;
                            }
                        }
                        match done_6? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        call(
                            world,
                            "os:unlink",
                            Args::new([text("down")]).with("dir_fd", slot_fd.clone()),
                        )
                        .await?;
                        fd = call(
                            world,
                            "os:open",
                            Args::new([text("down"), flags.clone(), Val::Int(420)])
                                .with("dir_fd", slot_fd.clone()),
                        )
                        .await?;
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
            let done_8 = block(async {
                let account = world
                    .call(&root_hermes_account, "__call__", Args::default())
                    .await?;
                if !account.is_none() {
                    call(
                        world,
                        "os:fchown",
                        Args::new([
                            fd.clone(),
                            world.get(&account, "pw_uid").await?,
                            world.get(&account, "pw_gid").await?,
                        ]),
                    )
                    .await?;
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
        let end_10 = block(async {
            call(world, "os:close", Args::new([slot_fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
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

/// `hermes_cli.gateway_multiplex_s6:_wait_down`
fn wait_down(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service_dir = locals.take("service_dir");
        let timeout_ms = locals.take("timeout_ms");
        let s6servicemanager = world
            .look_up("hermes_cli.service_manager:S6ServiceManager")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &s6servicemanager,
                    "_s6",
                    Args::new([
                        text("s6-svwait"),
                        text("-d"),
                        text("-t"),
                        call(world, "builtins:str", Args::new([timeout_ms.clone()])).await?,
                        call(world, "builtins:str", Args::new([service_dir.clone()])).await?,
                    ])
                    .with(
                        "timeout",
                        op(
                            world,
                            Op::Add,
                            &op(world, Op::Div, &timeout_ms, &Val::Int(1000)).await?,
                            &Val::Int(5),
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
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_multiplex_s6:logger")
                                .await?,
                            "debug",
                            Args::new([text("s6-svwait failed for %s"), service_dir.clone()])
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
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_multiplex_s6:bring_root_slot_up`
fn bring_root_slot_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut manager = locals.take("manager");
        manager = {
            let first_1 = manager.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_multiplex_s6:_manager",
                    Args::default(),
                )
                .await?
            }
        };
        let slot = call(
            world,
            "hermes_cli.gateway_multiplex_s6:named_slot_name",
            Args::new([text("default")]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_multiplex_s6:_set_down_marker",
            Args::new([op(
                world,
                Op::Div,
                &world.get(&manager, "scandir").await?,
                &slot,
            )
            .await?])
            .with("down", Val::Bool(false)),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&manager, "is_running", Args::new([slot.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(&manager, "restart", Args::new([slot.clone()]))
                .await?;
            return Ok(text("restarted the root gateway slot (s6)"));
        }
        world
            .call(&manager, "start", Args::new([slot.clone()]))
            .await?;
        Ok(text("started the root gateway slot (s6)"))
    })
}

/// `hermes_cli.gateway_multiplex_s6:_manager`
fn manager(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s6servicemanager = world
            .look_up("hermes_cli.service_manager:S6ServiceManager")
            .await?;
        world
            .call(&s6servicemanager, "__call__", Args::default())
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_multiplex_s6:fold_named_slot_intent",
        fold_named_slot_intent
    ),
    code!(
        "hermes_cli.gateway_multiplex_s6:named_slot_name",
        named_slot_name
    ),
    code!(
        "hermes_cli.gateway_multiplex_s6:running_named_slots",
        running_named_slots
    ),
    code!("hermes_cli.gateway_multiplex_s6:slot_is_up", slot_is_up),
    code!(
        "hermes_cli.gateway_multiplex_s6:park_named_slot",
        park_named_slot
    ),
    code!(
        "hermes_cli.gateway_multiplex_s6:_set_down_marker",
        set_down_marker
    ),
    code!("hermes_cli.gateway_multiplex_s6:_wait_down", wait_down),
    code!(
        "hermes_cli.gateway_multiplex_s6:bring_root_slot_up",
        bring_root_slot_up
    ),
    code!("hermes_cli.gateway_multiplex_s6:_manager", manager),
];
