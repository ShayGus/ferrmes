//! `hermes_cli.gateway_migrate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_migrate:ProfileGateway.is_default`
fn profile_gateway_is_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            equal(world, &world.get(&this, "name").await?, &text("default")).await?,
        ))
    })
}

/// `hermes_cli.gateway_migrate:ProfileGateway.service`
fn profile_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world.is_true(&world.get(&this, "services").await?).await? {
                item(world, &world.get(&this, "services").await?, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_migrate:ProfileGateway.has_gateway`
fn profile_gateway_has_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = Val::Bool(!world.get(&this, "pid").await?.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "services").await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:ProfileGateway.has_system_unit`
fn profile_gateway_has_system_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            contains(
                world,
                &world.get(&this, "services").await?,
                &Val::tuple([text("systemd"), Val::Bool(true)]),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.gateway_migrate:ProfileGateway.service_label`
fn profile_gateway_service_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world.is_true(&world.get(&this, "services").await?).await? {
                world
                    .call(
                        &text(" + "),
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 =
                                Each::of(world, &world.get(&this, "services").await?).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let s = thing_3;
                                all_1.push(
                                    call(
                                        world,
                                        "hermes_cli.gateway_migrate:_service_label",
                                        Args::new([s.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?
            } else {
                text("none")
            },
        )
    })
}

/// `hermes_cli.gateway_migrate:ProfileGateway.to_dict`
fn profile_gateway_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("profile"), world.get(&this, "name").await?);
            new_1.put(
                text("home"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "home").await?]),
                )
                .await?,
            );
            new_1.put(text("pid"), world.get(&this, "pid").await?);
            new_1.put(
                text("service"),
                if world.get(&this, "service").await?.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_service_dict",
                        Args::new([world.get(&this, "service").await?]),
                    )
                    .await?
                },
            );
            new_1.put(
                text("services"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &world.get(&this, "services").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let s = thing_4;
                        all_2.push(
                            call(
                                world,
                                "hermes_cli.gateway_migrate:_service_dict",
                                Args::new([s.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_2
                }),
            );
            new_1.put(text("run_as_user"), world.get(&this, "run_as_user").await?);
            new_1.put(text("uid"), world.get(&this, "uid").await?);
            new_1.put(
                text("runtime_home"),
                if world.get(&this, "runtime_home").await?.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "runtime_home").await?]),
                    )
                    .await?
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.gateway_migrate:_service_label`
fn service_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        let [part_1, part_2] = unpack(world, &service).await?;
        let kind = part_1;
        let system = part_2;
        if equal(world, &kind, &text("systemd")).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("systemd (");
                shown_3 += &shown(
                    world,
                    &if world.is_true(&system).await? {
                        text("system")
                    } else {
                        text("user")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(")");
                Val::from(shown_3)
            });
        }
        if equal(world, &kind, &text("s6")).await? {
            return Ok(text("s6 slot"));
        }
        Ok(if equal(world, &kind, &text("windows")).await? {
            text("Windows scheduled task")
        } else {
            kind.clone()
        })
    })
}

/// `hermes_cli.gateway_migrate:_remove_verb`
fn remove_verb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        Ok(
            if equal(
                world,
                &item(world, &service, &Val::Int(0)).await?,
                &text("s6"),
            )
            .await?
            {
                text("park")
            } else {
                text("uninstall")
            },
        )
    })
}

/// `hermes_cli.gateway_migrate:_service_dict`
fn service_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("kind"), item(world, &service, &Val::Int(0)).await?);
            new_1.put(text("system"), item(world, &service, &Val::Int(1)).await?);
            new_1.done()
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.secondaries`
fn migration_plan_secondaries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "profiles").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(!(world.is_true(&world.get(&p, "is_default").await?).await?)) {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.default`
fn migration_plan_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "profiles").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !(world.is_true(&world.get(&p, "is_default").await?).await?) {
                    continue;
                }
                found_1 = Some(p.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => return Err(Error::with_args("builtins:StopIteration", Vec::new())),
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.already_multiplexed`
fn migration_plan_already_multiplexed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "interrupted").await?)
            .await?
            || world
                .is_true(&world.get(&this, "standalone_secondaries").await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_2 = world.get(&this, "multiplex_flag_on").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = world.get(&this, "live_served").await?;
                        if world.is_true(&first_1).await? {
                            Val::Bool(
                                ordered(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&this, "live_served").await?]),
                                    )
                                    .await?,
                                    &Val::Int(1),
                                    std::cmp::Ordering::is_gt,
                                )
                                .await?,
                            )
                        } else {
                            first_1
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.standalone_secondaries`
fn migration_plan_standalone_secondaries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "secondaries").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_true(&world.get(&p, "has_gateway").await?).await?) {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.expected_served_names`
fn migration_plan_expected_served_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "profiles").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_true(&world.get(&p, "is_default").await?).await?
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &profile_is_parked,
                                    "__call__",
                                    Args::new([world.get(&p, "home").await?]),
                                )
                                .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(world.get(&p, "name").await?);
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.blocked`
fn migration_plan_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world.get(&this, "blockers").await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.target_service_kind`
fn migration_plan_target_service_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "default.service").await?.is_none() {
            return world.get(&this, "default.service").await;
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "secondaries").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !(!world.get(&p, "service").await?.is_none()) {
                    continue;
                }
                found_1 = Some(world.get(&p, "service").await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.target_run_as_user`
fn migration_plan_target_run_as_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "default.run_as_user").await?)
            .await?
        {
            return world.get(&this, "default.run_as_user").await;
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "secondaries").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !(world.is_true(&world.get(&p, "run_as_user").await?).await?) {
                    continue;
                }
                found_1 = Some(world.get(&p, "run_as_user").await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.to_dict`
fn migration_plan_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("default_home"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "default_home").await?]),
                )
                .await?,
            );
            new_1.put(
                text("profiles"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &world.get(&this, "profiles").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let p = thing_4;
                        all_2.push(world.call(&p, "to_dict", Args::default()).await?);
                    }
                    all_2
                }),
            );
            new_1.put(
                text("standalone_by_config"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "standalone_by_config").await?]),
                )
                .await?,
            );
            new_1.put(
                text("multiplex_flag_on"),
                world.get(&this, "multiplex_flag_on").await?,
            );
            new_1.put(text("live_served"), world.get(&this, "live_served").await?);
            new_1.put(
                text("already_multiplexed"),
                world.get(&this, "already_multiplexed").await?,
            );
            new_1.put(text("interrupted"), world.get(&this, "interrupted").await?);
            new_1.put(
                text("blockers"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "blockers").await?]),
                )
                .await?,
            );
            new_1.put(
                text("notices"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "notices").await?]),
                )
                .await?,
            );
            new_1.put(
                text("eligible"),
                world
                    .call(&this, "eligible_for_migration", Args::default())
                    .await?,
            );
            new_1.put(
                text("command"),
                world
                    .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.gateway_migrate:MigrationPlan.eligible_for_migration`
fn migration_plan_eligible_for_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_3 = Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "profiles").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "standalone_secondaries").await?]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                !(world
                                    .is_true(&world.get(&this, "already_multiplexed").await?)
                                    .await?),
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !(world.is_true(&world.get(&this, "blocked").await?).await?),
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:_home_env`
fn home_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_routing_process_hermes_home = world
            .look_up("hermes_constants:get_routing_process_hermes_home")
            .await?;
        let pin_process_hermes_home = world
            .look_up("hermes_constants:pin_process_hermes_home")
            .await?;
        let process_hermes_home_is_pinned = world
            .look_up("hermes_constants:process_hermes_home_is_pinned")
            .await?;
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let hermes_constants = world.look_up("hermes_constants").await?;
        let previous = call(world, "os:environ.get", Args::new([text("HERMES_HOME")])).await?;
        let pinned_here = Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&process_hermes_home_is_pinned, "__call__", Args::default())
                        .await?,
                )
                .await?),
        );
        if world.is_true(&pinned_here).await? {
            world
                .call(
                    &pin_process_hermes_home,
                    "__call__",
                    Args::new([world
                        .call(
                            &get_routing_process_hermes_home,
                            "__call__",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
        }
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
            )
            .await?;
        let new_1 = call(world, "builtins:str", Args::new([home.clone()])).await?;
        put_item(
            world,
            &world.look_up("os:environ").await?,
            &text("HERMES_HOME"),
            new_1,
        )
        .await?;
        world
            .set(&hermes_constants, "_default_hermes_root_memo", Val::None)
            .await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_3 = block(async {
            if world.is_true(&pinned_here).await? {
                world
                    .call(&pin_process_hermes_home, "__call__", Args::new([Val::None]))
                    .await?;
            }
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            if previous.is_none() {
                call(
                    world,
                    "os:environ.pop",
                    Args::new([text("HERMES_HOME"), Val::None]),
                )
                .await?;
            } else {
                let new_4 = previous.clone();
                put_item(
                    world,
                    &world.look_up("os:environ").await?,
                    &text("HERMES_HOME"),
                    new_4,
                )
                .await?;
            }
            world
                .set(&hermes_constants, "_default_hermes_root_memo", Val::None)
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_default_home`
fn default_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.gateway_migrate:_profile_homes`
fn profile_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles_to_serve = world
            .look_up("hermes_cli.profiles:profiles_to_serve")
            .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &profiles_to_serve,
                    "__call__",
                    Args::default()
                        .with("multiplex", Val::Bool(true))
                        .with("include_parked", Val::Bool(true)),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_live_gateway_pid`
fn live_gateway_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let live_gateway_pid_for_home = world
            .look_up("gateway.status:live_gateway_pid_for_home")
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &live_gateway_pid_for_home,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?,
            ));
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

/// `hermes_cli.gateway_migrate:_host_gateway_owner`
fn host_gateway_owner(locals: Locals) -> BoxFuture<'static, Result> {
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
            let host_gateway = world.look_up("gateway.host_attach:host_gateway").await?;
            return Ok(Flow::Return(
                world
                    .call(&host_gateway, "__call__", Args::default())
                    .await?,
            ));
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

/// `hermes_cli.gateway_migrate:_own_gateway_pid`
fn own_gateway_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let owner = locals.take("owner");
        let pid = call(
            world,
            "hermes_cli.gateway_migrate:_live_gateway_pid",
            Args::new([home.clone()]),
        )
        .await?;
        if pid.is_none()
            || owner.is_none()
            || (!equal(world, &pid, &world.get(&owner, "pid").await?).await?)
        {
            return Ok(pid.clone());
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let same_hermes_home = world.look_up("gateway.status:_same_hermes_home").await?;
            return Ok(Flow::Return(
                if world
                    .is_true(
                        &world
                            .call(
                                &same_hermes_home,
                                "__call__",
                                Args::new([
                                    call(
                                        world,
                                        "hermes_cli.gateway_migrate:Path",
                                        Args::new([world.get(&owner, "home").await?]),
                                    )
                                    .await?,
                                    call(
                                        world,
                                        "hermes_cli.gateway_migrate:Path",
                                        Args::new([home.clone()]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    pid.clone()
                } else {
                    Val::None
                },
            ));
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

/// `hermes_cli.gateway_migrate:_gateway_identity`
fn gateway_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let pid = locals.take("pid");
        let services = locals.take("services");
        let gateway_identity = world
            .look_up("hermes_cli.gateway_migrate_guards:gateway_identity")
            .await?;
        world
            .call(
                &gateway_identity,
                "__call__",
                Args::new([home.clone(), pid.clone(), services.clone()]),
            )
            .await
    })
}

/// `hermes_cli.gateway_migrate:_installed_services`
fn installed_services(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let found = list(vec![]);
        if world
            .is_true(
                &world
                    .call(&gw, "_running_under_s6", Args::default())
                    .await?,
            )
            .await?
        {
            let named_slot_name = world
                .look_up("hermes_cli.gateway_multiplex_s6:named_slot_name")
                .await?;
            let slot_is_up = world
                .look_up("hermes_cli.gateway_multiplex_s6:slot_is_up")
                .await?;
            let s6servicemanager = world
                .look_up("hermes_cli.service_manager:S6ServiceManager")
                .await?;
            let profile_name_for_home = world
                .look_up("hermes_constants:profile_name_for_home")
                .await?;
            let name = {
                let first_1 = world
                    .call(
                        &profile_name_for_home,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("default")
                }
            };
            let slot_dir = op(
                world,
                Op::Div,
                &world
                    .get(
                        &world
                            .call(&s6servicemanager, "__call__", Args::default())
                            .await?,
                        "scandir",
                    )
                    .await?,
                &world
                    .call(&named_slot_name, "__call__", Args::new([name.clone()]))
                    .await?,
            )
            .await?;
            if world
                .is_true(&world.call(&slot_dir, "is_dir", Args::default()).await?)
                .await?
                && ((equal(world, &name, &text("default")).await?)
                    || world
                        .is_true(
                            &world
                                .call(&slot_is_up, "__call__", Args::new([name.clone()]))
                                .await?,
                        )
                        .await?)
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([text("s6"), Val::Bool(false)])]),
                    )
                    .await?;
            }
            return Ok(found.clone());
        }
        let scope_2 = call(
            world,
            "hermes_cli.gateway_migrate:_home_env",
            Args::new([home.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if world
                .is_true(
                    &world
                        .call(&gw, "supports_systemd_services", Args::default())
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &found,
                        "extend",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 =
                                Each::of(world, &Val::tuple([Val::Bool(false), Val::Bool(true)]))
                                    .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let system = thing_6;
                                if !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &gw,
                                                        "get_systemd_unit_path",
                                                        Args::default()
                                                            .with("system", system.clone()),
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
                                all_4.push(Val::tuple([text("systemd"), system.clone()]));
                            }
                            all_4
                        })]),
                    )
                    .await?;
            }
            if world
                .is_true(&world.call(&gw, "is_macos", Args::default()).await?)
                .await?
                && world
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
                    .await?
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([text("launchd"), Val::Bool(false)])]),
                    )
                    .await?;
            }
            if world
                .is_true(&world.call(&gw, "is_windows", Args::default()).await?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_windows_task_installed",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([text("windows"), Val::Bool(false)])]),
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
        Ok(found.clone())
    })
}

/// `hermes_cli.gateway_migrate:_windows_task_installed`
fn windows_task_installed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gww = world.look_up("hermes_cli.gateway_windows").await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = world
                            .call(&gww, "is_task_registered", Args::default())
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            world
                                .call(&gww, "is_startup_entry_installed", Args::default())
                                .await?
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_migrate:_systemd_service_user`
fn systemd_service_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let services = locals.take("services");
        if !contains(
            world,
            &services,
            &Val::tuple([text("systemd"), Val::Bool(true)]),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let gw = world.look_up("hermes_cli.gateway").await?;
        let mut readable = Val::None;
        let mut user = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.gateway_migrate:_home_env",
            Args::new([home.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:unit_service_user",
                    Args::new([world
                        .call(
                            &gw,
                            "get_systemd_unit_path",
                            Args::default().with("system", Val::Bool(true)),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            readable = part_3;
            user = part_4;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(if world.is_true(&readable).await? {
            user.clone()
        } else {
            world
                .look_up("hermes_cli.gateway_migrate:UNKNOWN_ACCOUNT")
                .await?
        })
    })
}

/// `hermes_cli.gateway_migrate:_service_op`
fn service_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let system = locals.take("system");
        let verb = locals.take("verb");
        let home = locals.take("home");
        let run_as_user = locals.take("run_as_user");
        if equal(world, &kind, &text("s6")).await? {
            return call(
                world,
                "hermes_cli.gateway_migrate:_s6_slot_op",
                Args::new([verb.clone(), home.clone()]),
            )
            .await;
        }
        let gw = world.look_up("hermes_cli.gateway").await?;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "hermes_cli.gateway_migrate:_home_env",
                Args::new([home.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                if equal(world, &verb, &text("install")).await? {
                    if equal(world, &kind, &text("launchd")).await? {
                        world.call(&gw, "launchd_install", Args::default()).await?;
                    } else if equal(world, &kind, &text("windows")).await? {
                        let gww = world.look_up("hermes_cli.gateway_windows").await?;
                        world
                            .call(
                                &gww,
                                "install",
                                Args::default()
                                    .with("start_now", Val::Bool(true))
                                    .with("start_on_login", Val::Bool(true)),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &gw,
                                "systemd_install",
                                Args::default()
                                    .with("system", system.clone())
                                    .with("run_as_user", run_as_user.clone())
                                    .with("non_interactive", Val::Bool(true)),
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                }
                if equal(world, &verb, &text("enable")).await? {
                    if !equal(world, &kind, &text("systemd")).await? {
                        return Ok(Flow::Return(Val::None));
                    }
                    let enabled = world
                        .call(
                            &gw,
                            "_run_systemctl",
                            Args::new([list(vec![
                                text("enable"),
                                world.call(&gw, "get_service_name", Args::default()).await?,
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
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:RuntimeError",
                                Args::new([{
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("could not enable ");
                                    shown_4 += &shown(
                                        world,
                                        &world
                                            .call(&gw, "get_service_name", Args::default())
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str(" at boot (systemctl enable exited ");
                                    shown_4 += &shown(
                                        world,
                                        &world.get(&enabled, "returncode").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str("); a reboot would come up with no gateway");
                                    Val::from(shown_4)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .call(
                        &gw,
                        "_service_call",
                        Args::new([kind.clone(), verb.clone(), system.clone()]),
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
            if takes(world, &error_5, &world.name("builtins:SystemExit")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6 += &shown(world, &kind, ' ', "").await?;
                                shown_6.push_str(" ");
                                shown_6 += &shown(world, &verb, ' ', "").await?;
                                shown_6.push_str(" exited with status ");
                                shown_6 +=
                                    &shown(world, &world.get(&exc, "code").await?, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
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

/// `hermes_cli.gateway_migrate:_stop_gateway_process`
fn stop_gateway_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let stop_gateway_process = world
            .look_up("hermes_cli.profiles:_stop_gateway_process")
            .await?;
        world
            .call(&stop_gateway_process, "__call__", Args::new([home.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_s6_slot_op`
fn s6_slot_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let home = locals.take("home");
        let bring_root_slot_up = world
            .look_up("hermes_cli.gateway_multiplex_s6:bring_root_slot_up")
            .await?;
        let park_named_slot = world
            .look_up("hermes_cli.gateway_multiplex_s6:park_named_slot")
            .await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let name = {
            let first_1 = world
                .call(
                    &profile_name_for_home,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("default")
            }
        };
        if equal(world, &name, &text("default")).await? {
            if contains(world, &Val::tuple([text("start"), text("restart")]), &verb).await? {
                world
                    .call(&bring_root_slot_up, "__call__", Args::default())
                    .await?;
            }
            return Ok(Val::None);
        }
        if equal(world, &verb, &text("stop")).await? {
            world
                .call(&park_named_slot, "__call__", Args::new([name.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_spawn_detached_gateway`
fn spawn_detached_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let scope_1 = call(
            world,
            "hermes_cli.gateway_migrate:_home_env",
            Args::new([home.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&gw, "_spawn_detached_gateway", Args::default())
                    .await?,
            ));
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

/// `hermes_cli.gateway_migrate:_read_multiplex_flag`
fn read_multiplex_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let explicit_multiplex_flag = world
            .look_up("hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag")
            .await?;
        Ok(Val::Bool(matches!(
            world
                .call(
                    &explicit_multiplex_flag,
                    "__call__",
                    Args::new([default_home.clone()])
                )
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `hermes_cli.gateway_migrate:set_multiplex_flag`
fn set_multiplex_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg_path = locals.take("cfg_path");
        let value = locals.take("value");
        let write = locals.take("write");
        let user_config = call(
            world,
            "hermes_cli.gateway_migrate:require_readable_config_before_write",
            Args::new([cfg_path.clone()]),
        )
        .await?;
        world
            .call(
                &user_config,
                "pop",
                Args::new([text("multiplex_profiles"), Val::None]),
            )
            .await?;
        call(
            world,
            "hermes_cli.gateway_migrate:_set_nested",
            Args::new([
                user_config.clone(),
                text("gateway.multiplex_profiles"),
                value.clone(),
            ]),
        )
        .await?;
        world
            .call(
                &write,
                "__call__",
                Args::new([cfg_path.clone(), user_config.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_write_multiplex_flag`
fn write_multiplex_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let value = locals.take("value");
        call(
            world,
            "hermes_cli.gateway_migrate:set_multiplex_flag",
            Args::new([
                op(world, Op::Div, &default_home, &text("config.yaml")).await?,
                value.clone(),
                world
                    .look_up("hermes_cli.gateway_migrate:_write_user_config")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_profile_gateway_config`
fn profile_gateway_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
        let profile_runtime_scope = world.look_up("gateway.run:_profile_runtime_scope").await?;
        let suppress_plugin_discovery = world
            .look_up("hermes_cli.plugins_discovery:suppress_plugin_discovery")
            .await?;
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        let scope = if world
            .is_true(
                &world
                    .call(&profile_is_parked, "__call__", Args::new([home.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(&suppress_plugin_discovery, "__call__", Args::default())
                .await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        let scope_1 = world
            .call(
                &profile_runtime_scope,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = scope.clone();
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&load_gateway_config, "__call__", Args::default())
                        .await?,
                ));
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_multiplex_read_mode`
fn multiplex_read_mode(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        let set_multiplex_active = world
            .look_up("agent.secret_scope:set_multiplex_active")
            .await?;
        let previous = world
            .call(&is_multiplex_active, "__call__", Args::default())
            .await?;
        world
            .call(
                &set_multiplex_active,
                "__call__",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &set_multiplex_active,
                    "__call__",
                    Args::new([previous.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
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

/// `hermes_cli.gateway_migrate:_credential_probe`
fn credential_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_config = locals.take("platform_config");
        let extra = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([platform_config.clone(), text("extra"), Val::None]),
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
            "hermes_cli.gateway_migrate:SimpleNamespace",
            Args::default()
                .with("token", {
                    let first_2 = call(
                        world,
                        "builtins:getattr",
                        Args::new([platform_config.clone(), text("token"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([platform_config.clone(), text("api_key"), Val::None]),
                        )
                        .await?
                    }
                })
                .with(
                    "_app_id",
                    world
                        .call(&extra, "get", Args::new([text("app_id")]))
                        .await?,
                )
                .with(
                    "_client_id",
                    world
                        .call(&extra, "get", Args::new([text("client_id")]))
                        .await?,
                )
                .with(
                    "_bot_id",
                    world
                        .call(&extra, "get", Args::new([text("bot_id")]))
                        .await?,
                )
                .with(
                    "_project_secret",
                    world
                        .call(&extra, "get", Args::new([text("project_secret")]))
                        .await?,
                )
                .with("config", platform_config.clone()),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_credential_claims`
fn credential_claims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let gatewayrunner = world.look_up("gateway.run:GatewayRunner").await?;
        let claims = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&config, "platforms").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let platform = part_3;
            let platform_config = part_4;
            if !(world
                .is_true(&world.get(&platform_config, "enabled").await?)
                .await?)
            {
                continue;
            }
            let fp = world
                .call(
                    &gatewayrunner,
                    "_adapter_credential_fingerprint",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_migrate:_credential_probe",
                        Args::new([platform_config.clone()]),
                    )
                    .await?]),
                )
                .await?;
            if !fp.is_none() {
                let new_5 = world.get(&platform, "value").await?;
                put_item(
                    world,
                    &claims,
                    &Val::tuple([world.get(&platform, "value").await?, fp.clone()]),
                    new_5,
                )
                .await?;
            }
        }
        Ok(claims.clone())
    })
}

/// `hermes_cli.gateway_migrate:_credential_key_names`
fn credential_key_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_value = locals.take("platform_value");
        let credential_env_keys = world
            .look_up("hermes_cli.profile_channels:credential_env_keys")
            .await?;
        let names = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(&credential_env_keys, "__call__", Args::default())
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let pid = part_5;
                    if !(equal(world, &pid, &platform_value).await?) {
                        continue;
                    }
                    all_1.push(key.clone());
                }
                all_1
            })]),
        )
        .await?;
        Ok({
            let first_7 = world
                .call(&text("/"), "join", Args::new([names.clone()]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str("the ");
                    shown_6 += &shown(world, &platform_value, ' ', "").await?;
                    shown_6.push_str(" token");
                    Val::from(shown_6)
                }
            }
        })
    })
}

/// `hermes_cli.gateway_migrate:_ExclusiveClaims.__init__`
fn exclusive_claims_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let homes = locals.take("homes");
        world.set(&this, "_homes", homes.clone()).await?;
        world
            .set(&this, "_known", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_ExclusiveClaims.claims`
fn exclusive_claims_claims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform_value = locals.take("platform_value");
        let profile = locals.take("profile");
        let key = Val::tuple([platform_value.clone(), profile.clone()]);
        if !contains(world, &world.get(&this, "_known").await?, &key).await? {
            let non_exclusive_platforms = world
                .look_up("hermes_cli.profile_channels:non_exclusive_platforms")
                .await?;
            let new_1 = Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &non_exclusive_platforms,
                                "__call__",
                                Args::new([
                                    world
                                        .call(
                                            &world.get(&this, "_homes").await?,
                                            "get",
                                            Args::new([profile.clone()]),
                                        )
                                        .await?,
                                    list(vec![platform_value.clone()]),
                                ]),
                            )
                            .await?,
                    )
                    .await?),
            );
            put_item(world, &world.get(&this, "_known").await?, &key, new_1).await?;
        }
        item(world, &world.get(&this, "_known").await?, &key).await
    })
}

/// `hermes_cli.gateway_migrate:_ExclusiveClaims.parking_owner`
fn exclusive_claims_parking_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform_value = locals.take("platform_value");
        let holders = locals.take("holders");
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "claims",
                        Args::new([
                            platform_value.clone(),
                            item(world, &holders, &Val::Int(-1)).await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &item(
                    world,
                    &holders,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "claims",
                                Args::new([platform_value.clone(), p.clone()]),
                            )
                            .await?,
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
        })
    })
}

/// `hermes_cli.gateway_migrate:duplicate_credential_lines`
fn duplicate_credential_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configs = locals.take("configs");
        let homes = locals.take("homes");
        let holders = NewDict::default().done();
        let exclusive = call(
            world,
            "hermes_cli.gateway_migrate:_ExclusiveClaims",
            Args::new([{
                let first_1 = homes.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        let lines = list(vec![]);
        let mut claim = Val::None;
        let mut platform_value = Val::None;
        let mut owner = Val::None;
        let mut key = Val::None;
        let mut each_2 = Each::of(world, &configs).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let name = part_4;
            let cfg = part_5;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_credential_claims",
                            Args::new([cfg.clone()]),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                claim = part_8;
                platform_value = part_9;
                world
                    .call(
                        &world
                            .call(
                                &holders,
                                "setdefault",
                                Args::new([claim.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([name.clone()]),
                    )
                    .await?;
                owner = if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([item(world, &holders, &claim).await?]),
                    )
                    .await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &exclusive,
                            "parking_owner",
                            Args::new([
                                platform_value.clone(),
                                item(world, &holders, &claim).await?,
                            ]),
                        )
                        .await?
                } else {
                    Val::None
                };
                if owner.is_none() {
                    continue;
                }
                key = call(
                    world,
                    "hermes_cli.gateway_migrate:_credential_key_names",
                    Args::new([platform_value.clone()]),
                )
                .await?;
                world.call(&lines, "append", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("Profiles '");
shown_10 += &shown(world, &owner, ' ', "").await?;
shown_10.push_str("' and '");
shown_10 += &shown(world, &name, ' ', "").await?;
shown_10.push_str("' both hold the same ");
shown_10 += &shown(world, &platform_value, ' ', "").await?;
shown_10.push_str(" credential (");
shown_10 += &shown(world, &key, ' ', "").await?;
shown_10.push_str("): one platform token can serve only one gateway, so the bot answers from whichever profile claims it first and the other's adapter is parked. Give '");
shown_10 += &shown(world, &name, ' ', "").await?;
shown_10.push_str("' its own bot token, or remove ");
shown_10 += &shown(world, &key, ' ', "").await?;
shown_10.push_str(" from the profile that should not own it (or keep it in ");
shown_10 += &shown(world, &owner, ' ', "").await?;
shown_10.push_str(" and route ");
shown_10 += &shown(world, &name, ' ', "").await?;
shown_10.push_str("'s chats with profile_routes — gateway.profile_routes in ");
shown_10 += &shown(world, &owner, ' ', "").await?;
shown_10.push_str("'s config.yaml), then run ");
shown_10 += &shown(world, &world.look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND").await?, ' ', "").await?;
shown_10.push_str(".");
Val::from(shown_10) }])).await?;
            }
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.gateway_migrate:duplicate_credential_findings`
fn duplicate_credential_findings(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configs = list(vec![]);
        let homes = call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "hermes_cli.gateway_migrate:_profile_homes",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.gateway_migrate:_multiplex_read_mode",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 =
                Each::of(world, &world.call(&homes, "items", Args::default()).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let name = part_5;
                let home = part_6;
                let scope_7 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_7).await?;
                let done_8 = block(async {
                    world
                        .call(
                            &configs,
                            "append",
                            Args::new([Val::tuple([
                                name.clone(),
                                call(
                                    world,
                                    "hermes_cli.gateway_migrate:_profile_gateway_config",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                            ])]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_7, done_8).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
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
        call(
            world,
            "hermes_cli.gateway_migrate:duplicate_credential_lines",
            Args::new([configs.clone(), homes.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_check_duplicate_credentials`
fn check_duplicate_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let configs = locals.take("configs");
        world
            .call(
                &world.get(&plan, "blockers").await?,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_migrate:duplicate_credential_lines",
                    Args::new([
                        list({
                            let mut all_1 = Vec::new();
                            let mut each_2 =
                                Each::of(world, &world.get(&plan, "profiles").await?).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let p = thing_3;
                                if !(contains(world, &configs, &world.get(&p, "name").await?)
                                    .await?)
                                {
                                    continue;
                                }
                                all_1.push(Val::tuple([
                                    world.get(&p, "name").await?,
                                    item(world, &configs, &world.get(&p, "name").await?).await?,
                                ]));
                            }
                            all_1
                        }),
                        {
                            let new_4 = NewDict::default();
                            let mut each_5 =
                                Each::of(world, &world.get(&plan, "profiles").await?).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let p = thing_6;
                                new_4.put(
                                    world.get(&p, "name").await?,
                                    world.get(&p, "home").await?,
                                );
                            }
                            new_4.done()
                        },
                    ]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:platform_serves_profile_prefix`
fn platform_serves_profile_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_value = locals.take("platform_value");
        let home = locals.take("home");
        if home.is_none() {
            return call(
                world,
                "hermes_cli.gateway_migrate:_serves_profile_prefix",
                Args::new([platform_value.clone()]).with("discover", Val::Bool(true)),
            )
            .await;
        }
        let bind_profile_scope = world
            .look_up("agent.runtime_scope:bind_profile_scope")
            .await?;
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        let scope_1 = world
            .call(
                &bind_profile_scope,
                "__call__",
                Args::new([home.clone()]).with("hydrate_secrets", Val::Bool(false)),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.gateway_migrate:_serves_profile_prefix",
                    Args::new([platform_value.clone()]).with(
                        "discover",
                        Val::Bool(
                            !(world
                                .is_true(
                                    &world
                                        .call(
                                            &profile_is_parked,
                                            "__call__",
                                            Args::new([home.clone()]),
                                        )
                                        .await?,
                                )
                                .await?),
                        ),
                    ),
                )
                .await?,
            ));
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

/// `hermes_cli.gateway_migrate:_serves_profile_prefix`
fn serves_profile_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_value = locals.take("platform_value");
        let discover = locals.take("discover");
        let baseplatformadapter = Shared::of(
            world
                .look_up("gateway.platforms.base:BasePlatformAdapter")
                .await?,
        );
        let declares = world.closure(
            "hermes_cli.gateway_migrate:_serves_profile_prefix.<locals>._declares",
            &[],
            serves_profile_prefix_declares,
            vec![Param {
                name: "cls",
                kind: "",
                default: None,
            }],
            &[("BasePlatformAdapter", &baseplatformadapter)],
        );
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let platform = world.look_up("gateway.config:Platform").await?;
            let builtin_adapters = world.look_up("gateway.run:_BUILTIN_ADAPTERS").await?;
            let builtin_adapter_import =
                world.look_up("gateway.run:_builtin_adapter_import").await?;
            let spec = world
                .call(
                    &builtin_adapters,
                    "get",
                    Args::new([world
                        .call(&platform, "__call__", Args::new([platform_value.clone()]))
                        .await?]),
                )
                .await?;
            if !spec.is_none() {
                let [part_3, part_4] = unpack(
                    world,
                    &world
                        .call(
                            &builtin_adapter_import,
                            "__call__",
                            Args::new([
                                item(world, &spec, &Val::Int(0)).await?,
                                item(world, &spec, &Val::Int(1)).await?,
                                item(world, &spec, &Val::Int(2)).await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
                let adapter_cls = part_3;
                let _ok_ = part_4;
                return Ok(Flow::Return(
                    world
                        .call(&declares, "__call__", Args::new([adapter_cls.clone()]))
                        .await?,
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
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            if world.is_true(&discover).await? {
                let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
                world
                    .call(&discover_plugins, "__call__", Args::default())
                    .await?;
            }
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            let entry = {
                let first_7 = world
                    .call(
                        &platform_registry,
                        "get",
                        Args::new([platform_value.clone()]),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    world
                        .call(
                            &platform_registry,
                            "loaded_entry_any_scope",
                            Args::new([platform_value.clone()]),
                        )
                        .await?
                }
            };
            if !entry.is_none() {
                let factory = world.get(&entry, "adapter_factory").await?;
                if world
                    .is_true(
                        &world
                            .call(&declares, "__call__", Args::new([factory.clone()]))
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                let importlib = world.look_up("importlib").await?;
                let module = world
                    .call(
                        &importlib,
                        "import_module",
                        Args::new([world.get(&factory, "__module__").await?]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Bool({
                    let mut found_8 = false;
                    let mut each_10 = Each::of(
                        world,
                        &call(world, "builtins:dir", Args::new([module.clone()])).await?,
                    )
                    .await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let name = thing_11;
                        if (world
                            .is_true(
                                &world
                                    .call(
                                        &declares,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([module.clone(), name.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                })));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_migrate:_serves_profile_prefix.<locals>._declares`
fn serves_profile_prefix_declares(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let baseplatformadapter = locals.shared("BasePlatformAdapter");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&cls, &world.name("builtins:type")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "builtins:issubclass",
                        Args::new([cls.clone(), baseplatformadapter.get()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    cls.clone(),
                                    text("serves_profile_prefix"),
                                    Val::Bool(false),
                                ]),
                            )
                            .await?]),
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

/// `hermes_cli.gateway_migrate:_listener_url`
fn listener_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_cfg = locals.take("default_cfg");
        let platform_value = locals.take("platform_value");
        let profile = locals.take("profile");
        let platform = world.look_up("gateway.config:Platform").await?;
        let mut extra = NewDict::default().done();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            extra = {
                let first_3 = world
                    .get(
                        &{
                            let first_4 = world
                                .call(
                                    &world.get(&default_cfg, "platforms").await?,
                                    "get",
                                    Args::new([world
                                        .call(
                                            &platform,
                                            "__call__",
                                            Args::new([platform_value.clone()]),
                                        )
                                        .await?]),
                                )
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                call(
                                    world,
                                    "hermes_cli.gateway_migrate:SimpleNamespace",
                                    Args::default().with("extra", NewDict::default().done()),
                                )
                                .await?
                            }
                        },
                        "extra",
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let defaults = {
            let new_5 = NewDict::default();
            new_5.put(
                text("api_server"),
                Val::tuple([text("127.0.0.1"), Val::Int(8642)]),
            );
            new_5.put(
                text("webhook"),
                Val::tuple([text("0.0.0.0"), Val::Int(8644)]),
            );
            new_5.done()
        };
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &defaults,
                    "get",
                    Args::new([
                        platform_value.clone(),
                        Val::tuple([text("<host>"), text("<port>")]),
                    ]),
                )
                .await?,
        )
        .await?;
        let mut host = part_6;
        let mut port = part_7;
        host = {
            let first_8 = world.call(&extra, "get", Args::new([text("host")])).await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                host.clone()
            }
        };
        port = {
            let first_9 = world.call(&extra, "get", Args::new([text("port")])).await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                port.clone()
            }
        };
        let tail = world
            .call(
                &{
                    let new_10 = NewDict::default();
                    new_10.put(text("api_server"), text("/v1/..."));
                    new_10.put(text("webhook"), text("/webhooks/<route>"));
                    new_10.done()
                },
                "get",
                Args::new([platform_value.clone(), text("/...")]),
            )
            .await?;
        let format_url_host = world
            .look_up("hermes_cli.url_utils:format_url_host")
            .await?;
        Ok({
            let mut shown_11 = String::new();
            shown_11.push_str("http://");
            shown_11 += &shown(
                world,
                &world
                    .call(&format_url_host, "__call__", Args::new([host.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_11.push_str(":");
            shown_11 += &shown(world, &port, ' ', "").await?;
            shown_11.push_str("/p/");
            shown_11 += &shown(world, &profile, ' ', "").await?;
            shown_11 += &shown(world, &tail, ' ', "").await?;
            Val::from(shown_11)
        })
    })
}

/// `hermes_cli.gateway_migrate:_check_secondary_port_binders`
fn check_secondary_port_binders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let configs = locals.take("configs");
        let shared_listener_mirror_platforms = world
            .look_up("gateway.config:SHARED_LISTENER_MIRROR_PLATFORMS")
            .await?;
        let platform = world.look_up("gateway.config:Platform").await?;
        let platform_binds_port = world.look_up("gateway.config:platform_binds_port").await?;
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        let default_cfg = world
            .call(&configs, "get", Args::new([text("default")]))
            .await?;
        let default_platforms = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([default_cfg.clone(), text("platforms"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let default_listener = Val::Bool({
            let mut found_2 = false;
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    world.get(&platform, "API_SERVER").await?,
                    world.get(&platform, "WEBHOOK").await?,
                ]),
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let p = thing_5;
                if (world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world
                                    .call(&default_platforms, "get", Args::new([p.clone()]))
                                    .await?,
                                text("enabled"),
                                Val::Bool(false),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        });
        let mut platform_2 = Val::None;
        let mut platform_config = Val::None;
        let mut each_6 = Each::of(world, &world.get(&plan, "secondaries").await?).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let profile = thing_7;
            let cfg = world
                .call(
                    &configs,
                    "get",
                    Args::new([world.get(&profile, "name").await?]),
                )
                .await?;
            if cfg.is_none() {
                continue;
            }
            let mut each_8 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&cfg, "platforms").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                platform_2 = part_10;
                platform_config = part_11;
                if !(world
                    .is_true(&world.get(&platform_config, "enabled").await?)
                    .await?)
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &platform_binds_port,
                                    "__call__",
                                    Args::new([
                                        world.get(&platform_2, "value").await?,
                                        world.get(&platform_config, "extra").await?,
                                    ])
                                    .with("home", world.get(&profile, "home").await?)
                                    .with(
                                        "discover",
                                        Val::Bool(
                                            !(world
                                                .is_true(
                                                    &world
                                                        .call(
                                                            &profile_is_parked,
                                                            "__call__",
                                                            Args::new([world
                                                                .get(&profile, "home")
                                                                .await?]),
                                                        )
                                                        .await?,
                                                )
                                                .await?),
                                        ),
                                    ),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                if (!contains(
                    world,
                    &shared_listener_mirror_platforms,
                    &world.get(&platform_2, "value").await?,
                )
                .await?)
                    && !world.is_true(&default_listener).await?
                {
                    world.call(&if world.is_true(&world.get(&profile, "has_gateway").await?).await? { world.get(&plan, "blockers").await? } else { world.get(&plan, "notices").await? }, "append", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("Profile '");
shown_12 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
shown_12.push_str("' enables ");
shown_12 += &shown(world, &world.get(&platform_2, "value").await?, ' ', "").await?;
shown_12.push_str(", which binds its own port; under multiplex it is served at /p/");
shown_12 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
shown_12.push_str("/ on the default profile's api_server or webhook listener, and the default profile enables neither. Enable api_server (or webhook) on the default profile first.");
Val::from(shown_12) }])).await?;
                } else if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:platform_serves_profile_prefix",
                            Args::new([
                                world.get(&platform_2, "value").await?,
                                world.get(&profile, "home").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&world.get(&plan, "notices").await?, "append", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("Profile '");
shown_13 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
shown_13.push_str("': ");
shown_13 += &shown(world, &world.get(&platform_2, "value").await?, ' ', "").await?;
shown_13.push_str(" moves onto the default listener at ");
shown_13 += &shown(world, &call(world, "hermes_cli.gateway_migrate:_listener_url", Args::new([default_cfg.clone(), world.get(&platform_2, "value").await?, world.get(&profile, "name").await?])).await?, ' ', "").await?;
shown_13.push_str(" (its key/secret is unchanged; update clients that call the old per-profile port).");
Val::from(shown_13) }])).await?;
                } else {
                    world.call(&world.get(&plan, "blockers").await?, "append", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("Profile '");
shown_14 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
shown_14.push_str("' enables ");
shown_14 += &shown(world, &world.get(&platform_2, "value").await?, ' ', "").await?;
shown_14.push_str(", which binds its own port and has no /p/");
shown_14 += &shown(world, &world.get(&profile, "name").await?, ' ', "").await?;
shown_14.push_str("/ ingress on the default listener yet; the multiplexer would skip the whole profile. Disable it there (platforms.");
shown_14 += &shown(world, &world.get(&platform_2, "value").await?, ' ', "").await?;
shown_14.push_str(".enabled: false) or add a /p/<profile>/ ingress for it first.");
Val::from(shown_14) }])).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_load_profile_configs`
fn load_profile_configs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let configs = NewDict::default().done();
        let scope_1 = call(
            world,
            "hermes_cli.gateway_migrate:_multiplex_read_mode",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut exc = Val::None;
            let mut each_3 = Each::of(world, &world.get(&plan, "profiles").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let profile = thing_4;
                let mut done_5 = block(async {
                    let new_6 = call(
                        world,
                        "hermes_cli.gateway_migrate:_profile_gateway_config",
                        Args::new([world.get(&profile, "home").await?]),
                    )
                    .await?;
                    put_item(world, &configs, &world.get(&profile, "name").await?, new_6).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_5 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                        exc = Val::from(error_7.clone());
                        done_5 = block(async {
                            world
                                .call(
                                    &world.get(&plan, "blockers").await?,
                                    "append",
                                    Args::new([{
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("Profile '");
                                        shown_8 += &shown(
                                            world,
                                            &world.get(&profile, "name").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_8.push_str("': could not load its gateway config (");
                                        shown_8 += &shown(world, &exc, ' ', "").await?;
                                        shown_8.push_str(").");
                                        Val::from(shown_8)
                                    }]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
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
        Ok(configs.clone())
    })
}

/// `hermes_cli.gateway_migrate:build_migration_plan`
fn build_migration_plan(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded_served_profiles = world
            .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
            .await?;
        let default_home = call(
            world,
            "hermes_cli.gateway_migrate:_default_home",
            Args::default(),
        )
        .await?;
        let owner = call(
            world,
            "hermes_cli.gateway_migrate:_host_gateway_owner",
            Args::default(),
        )
        .await?;
        let profiles = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.gateway_migrate:_profile_homes",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let home = part_4;
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_own_gateway_pid",
                        Args::new([home.clone(), owner.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_installed_services",
                        Args::new([home.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let pid = part_5;
            let services = part_6;
            let [part_7, part_8] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_gateway_identity",
                    Args::new([home.clone(), pid.clone(), services.clone()]),
                )
                .await?,
            )
            .await?;
            let uid = part_7;
            let runtime_home = part_8;
            world
                .call(
                    &profiles,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_migrate:ProfileGateway",
                        Args::default()
                            .with("name", name.clone())
                            .with("home", home.clone())
                            .with("pid", pid.clone())
                            .with("services", services.clone())
                            .with(
                                "run_as_user",
                                call(
                                    world,
                                    "hermes_cli.gateway_migrate:_systemd_service_user",
                                    Args::new([home.clone(), services.clone()]),
                                )
                                .await?,
                            )
                            .with("uid", uid.clone())
                            .with(
                                "runtime_home",
                                if equal(world, &runtime_home, &home).await? {
                                    Val::None
                                } else {
                                    runtime_home.clone()
                                },
                            ),
                    )
                    .await?]),
                )
                .await?;
        }
        let plan = call(
            world,
            "hermes_cli.gateway_migrate:MigrationPlan",
            Args::default()
                .with("default_home", default_home.clone())
                .with("profiles", profiles.clone())
                .with(
                    "multiplex_flag_on",
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_read_multiplex_flag",
                        Args::new([default_home.clone()]),
                    )
                    .await?,
                )
                .with(
                    "live_served",
                    world
                        .call(
                            &recorded_served_profiles,
                            "__call__",
                            Args::new([default_home.clone()]),
                        )
                        .await?,
                )
                .with(
                    "manifest",
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_read_manifest",
                        Args::new([default_home.clone()]),
                    )
                    .await?,
                ),
        )
        .await?;
        let profiles_to_serve = world
            .look_up("hermes_cli.profiles:profiles_to_serve")
            .await?;
        let foldable = set(world, {
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_profile_homes",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let name_2 = part_12;
                let _home_2 = part_13;
                all_9.push(name_2.clone());
            }
            all_9
        })
        .await?;
        world
            .set(
                &plan,
                "standalone_by_config",
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(
                            world,
                            &world
                                .call(
                                    &profiles_to_serve,
                                    "__call__",
                                    Args::new([Val::Bool(true)])
                                        .with("include_standalone", Val::Bool(true)),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let [part_17, part_18] = unpack(world, &thing_16).await?;
                            let name_2 = part_17;
                            let _home_2 = part_18;
                            if !((!equal(world, &name_2, &text("default")).await?)
                                && (!contains(world, &foldable, &name_2).await?))
                            {
                                continue;
                            }
                            all_14.push(name_2.clone());
                        }
                        all_14
                    })]),
                )
                .await?,
            )
            .await?;
        world
            .set(&plan, "interrupted", {
                let first_19 = world.get(&plan, "multiplex_flag_on").await?;
                if world.is_true(&first_19).await? {
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_manifest_not_yet_served",
                        Args::new([
                            world.get(&plan, "manifest").await?,
                            world.get(&plan, "live_served").await?,
                        ]),
                    )
                    .await?
                } else {
                    first_19
                }
            })
            .await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&plan, "profiles").await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            world
                .call(
                    &world.get(&plan, "notices").await?,
                    "append",
                    Args::new([text("Only one profile exists: nothing to multiplex.")]),
                )
                .await?;
            return Ok(plan.clone());
        }
        let configs = call(
            world,
            "hermes_cli.gateway_migrate:_load_profile_configs",
            Args::new([plan.clone()]),
        )
        .await?;
        let mut each_20 = Each::of(
            world,
            &world
                .look_up("hermes_cli.gateway_migrate:_PREFLIGHT_CHECKS")
                .await?,
        )
        .await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let check = thing_21;
            world
                .call(
                    &check,
                    "__call__",
                    Args::new([plan.clone(), configs.clone()]),
                )
                .await?;
        }
        let auto_migration_blockers = world
            .look_up("hermes_cli.gateway_migrate_guards:auto_migration_blockers")
            .await?;
        world
            .call(
                &world.get(&plan, "notices").await?,
                "extend",
                Args::new([list({
                    let mut all_22 = Vec::new();
                    let mut each_23 = Each::of(
                        world,
                        &world
                            .call(
                                &auto_migration_blockers,
                                "__call__",
                                Args::new([plan.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_24) = each_23.next(world).await? {
                        let b = thing_24;
                        all_22.push({
                            let mut shown_25 = String::new();
                            shown_25.push_str("Not migrated automatically by `hermes update`: ");
                            shown_25 += &shown(world, &b, ' ', "").await?;
                            Val::from(shown_25)
                        });
                    }
                    all_22
                })]),
            )
            .await?;
        world.call(&world.get(&plan, "notices").await?, "append", Args::new([text("Profiles created after the migration are served by the running multiplexer as soon as they exist (it rescans profiles/ on create/delete and every 30s).")])).await?;
        Ok(plan.clone())
    })
}

/// `hermes_cli.gateway_migrate:_print`
fn print(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `hermes_cli.gateway_migrate:_signalled_gateways`
fn signalled_gateways(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let who = world.closure(
            "hermes_cli.gateway_migrate:_signalled_gateways.<locals>._who",
            &[],
            signalled_gateways_who,
            vec![
                Param {
                    name: "p",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "suffix",
                    kind: "",
                    default: Some(text("")),
                },
            ],
            &[],
        );
        let signalled = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.get(&plan, "standalone_secondaries").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_true(&world.get(&p, "pid").await?).await?
                    || world.is_true(&world.get(&p, "services").await?).await?)
                {
                    continue;
                }
                all_1.push(world.call(&who, "__call__", Args::new([p.clone()])).await?);
            }
            all_1
        });
        let default = world.get(&plan, "default").await?;
        if world
            .is_true(&world.get(&default, "services").await?)
            .await?
            || world.is_true(&world.get(&default, "pid").await?).await?
        {
            world
                .call(
                    &signalled,
                    "append",
                    Args::new([world
                        .call(
                            &who,
                            "__call__",
                            Args::new([default.clone(), text(", restarted onto the new flag")]),
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(signalled.clone())
    })
}

/// `hermes_cli.gateway_migrate:_signalled_gateways.<locals>._who`
fn signalled_gateways_who(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let suffix = locals.take("suffix");
        let where_ = if world.is_true(&world.get(&p, "pid").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("pid ");
                shown_1 += &shown(world, &world.get(&p, "pid").await?, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("supervised by ");
                shown_2 += &shown(
                    world,
                    &world.call(&p, "service_label", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            }
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
            shown_3.push_str(" (");
            shown_3 += &shown(world, &where_, ' ', "").await?;
            shown_3 += &shown(world, &suffix, ' ', "").await?;
            shown_3.push_str(")");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.gateway_migrate:format_plan`
fn format_plan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let dry_run = locals.take("dry_run");
        let head = if world.is_true(&dry_run).await? {
            text("Migration plan (dry run — nothing changed)")
        } else {
            text("Migration plan")
        };
        let mut lines = list(vec![
            head.clone(),
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  default home: ");
                shown_1 += &shown(world, &world.get(&plan, "default_home").await?, ' ', "").await?;
                Val::from(shown_1)
            },
            text(""),
            text("  profile      gateway pid   service"),
        ]);
        let mut p = Val::None;
        let mut each_2 = Each::of(world, &world.get(&plan, "profiles").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            p = thing_3;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  ");
                        shown_4 += &shown(world, &world.get(&p, "name").await?, ' ', "<12").await?;
                        shown_4.push_str(" ");
                        shown_4 += &shown(
                            world,
                            &{
                                let first_5 = world.get(&p, "pid").await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("-")
                                }
                            },
                            's',
                            "<13",
                        )
                        .await?;
                        shown_4.push_str(" ");
                        shown_4 += &shown(
                            world,
                            &world.call(&p, "service_label", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&plan, "standalone_by_config").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str(
                            "  Standalone by config (gateway.standalone: true), left alone: ",
                        );
                        shown_6 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world.get(&plan, "standalone_by_config").await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            world.call(&lines, "append", Args::new([text("    (temporary compatibility shim; remove the key and re-run once the gaps it covers for you are fixed)")])).await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        if world
            .is_true(&world.get(&plan, "already_multiplexed").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("  ✓ The default gateway is already multiplexing"),
                            &if world
                                .is_true(&world.get(&plan, "live_served").await?)
                                .await?
                            {
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str(" (serving ");
                                    shown_7 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &text(", "),
                                                "join",
                                                Args::new([world
                                                    .get(&plan, "live_served")
                                                    .await?]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_7.push_str(")");
                                    Val::from(shown_7)
                                }
                            } else {
                                text(" (flag on)")
                            },
                        )
                        .await?,
                        &text("."),
                    )
                    .await?]),
                )
                .await?;
            return Ok(lines.clone());
        }
        if world
            .is_true(&world.get(&plan, "interrupted").await?)
            .await?
        {
            world.call(&lines, "append", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("  ↻ An earlier migration was interrupted before the default gateway came up (flag on, no live multiplexer; manifest ");
shown_8 += &shown(world, &op(world, Op::Div, &world.get(&plan, "default_home").await?, &world.look_up("hermes_cli.gateway_migrate:MANIFEST_NAME").await?).await?, ' ', "").await?;
shown_8.push_str("); this run resumes it.");
Val::from(shown_8) }])).await?;
        } else if world
            .is_true(&world.get(&plan, "multiplex_flag_on").await?)
            .await?
            && world
                .is_true(&world.get(&plan, "standalone_secondaries").await?)
                .await?
        {
            world.call(&lines, "append", Args::new([text("  ↻ Half-migrated host: the flag is on, but the profile(s) below still own a gateway. This run converges them.")])).await?;
        }
        let steps = list(vec![]);
        let signalled = call(
            world,
            "hermes_cli.gateway_migrate:_signalled_gateways",
            Args::new([plan.clone()]),
        )
        .await?;
        let mut each_9 =
            Each::of(world, &world.get(&plan, "standalone_secondaries").await?).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            p = thing_10;
            let what = world.call(&text(" + "), "join", Args::new([list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &Val::tuple([if world.is_true(&world.get(&p, "pid").await?).await? { { let mut shown_14 = String::new();
shown_14.push_str("stop pid ");
shown_14 += &shown(world, &world.get(&p, "pid").await?, ' ', "").await?;
Val::from(shown_14) } } else { text("") }, world.call(&text(" + "), "join", Args::new([list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &world.get(&p, "services").await?).await?;
while let Some(thing_17) = each_16.next(world).await? {
let s = thing_17;
all_15.push({ let mut shown_18 = String::new();
shown_18 += &shown(world, &call(world, "hermes_cli.gateway_migrate:_remove_verb", Args::new([s.clone()])).await?, ' ', "").await?;
shown_18.push_str(" ");
shown_18 += &shown(world, &call(world, "hermes_cli.gateway_migrate:_service_label", Args::new([s.clone()])).await?, ' ', "").await?;
Val::from(shown_18) });
}
all_15 })])).await?])).await?;
while let Some(thing_13) = each_12.next(world).await? {
let x = thing_13;
if !world.is_true(&x).await? { continue; }
all_11.push(x.clone());
}
all_11 })])).await?;
            world
                .call(
                    &steps,
                    "append",
                    Args::new([{
                        let mut shown_19 = String::new();
                        shown_19.push_str("  - ");
                        shown_19 += &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                        shown_19.push_str(": ");
                        shown_19 += &shown(world, &what, ' ', "").await?;
                        Val::from(shown_19)
                    }]),
                )
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&plan, "profiles").await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return op(
                world,
                Op::Add,
                &lines,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_plan_tail",
                    Args::new([plan.clone()]),
                )
                .await?,
            )
            .await;
        }
        if !world.is_true(&steps).await? {
            world.call(&lines, "append", Args::new([text("  No secondary profile runs its own gateway; the only step is turning the flag on:")])).await?;
        } else {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_20 = Vec::new();
                    all_20.push(text("  Steps:"));
                    all_20.extend(world.items(&steps).await?);
                    all_20
                }),
            )
            .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_21 = String::new();
                    shown_21.push_str("  - default: set gateway.multiplex_profiles: true in ");
                    shown_21 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&plan, "default_home").await?,
                            &text("config.yaml"),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_21)
                }]),
            )
            .await?;
        let target = if !world.get(&plan, "manifest").await?.is_none() {
            item(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_resume_target",
                    Args::new([plan.clone()]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?
        } else {
            world
                .call(&plan, "target_service_kind", Args::default())
                .await?
        };
        world
            .call(
                &lines,
                "append",
                Args::new([op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_22 = String::new();
                            shown_22.push_str("  - default: ");
                            shown_22 += &shown(
                                world,
                                &if world
                                    .is_true(&world.get(&plan, "default.has_gateway").await?)
                                    .await?
                                {
                                    text("restart")
                                } else {
                                    text("start")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_22.push_str(" the gateway");
                            Val::from(shown_22)
                        },
                        &if world.is_true(&target).await? {
                            {
                                let mut shown_23 = String::new();
                                shown_23.push_str(" via ");
                                shown_23 += &shown(
                                    world,
                                    &item(world, &target, &Val::Int(0)).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_23)
                            }
                        } else {
                            text(" (detached)")
                        },
                    )
                    .await?,
                    &{
                        let mut shown_24 = String::new();
                        shown_24.push_str(", verify it serves ");
                        shown_24 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&plan, "expected_served_names").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_24.push_str(" profiles");
                        Val::from(shown_24)
                    },
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_25 = String::new();
                    shown_25.push_str("  - record the previous state in ");
                    shown_25 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&plan, "default_home").await?,
                            &world
                                .look_up("hermes_cli.gateway_migrate:MANIFEST_NAME")
                                .await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_25.push_str(
                        " (used to undo a FAILED apply, and to resume this command after a crash)",
                    );
                    Val::from(shown_25)
                }]),
            )
            .await?;
        if world.is_true(&signalled).await? {
            lines = change(world, Op::Add, &lines, &list(vec![text(""), op(world, Op::Add, &op(world, Op::Add, &text("  ⚠ This SIGTERMs running gateway process(es): "), &world.call(&text(", "), "join", Args::new([signalled.clone()])).await?).await?, &text(".")).await?, text("    They drain in-flight turns and exit; their profiles are served by the host gateway afterwards.")])).await?;
        }
        op(
            world,
            Op::Add,
            &lines,
            &call(
                world,
                "hermes_cli.gateway_migrate:_plan_tail",
                Args::new([plan.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_plan_tail`
fn plan_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let mut lines = list(vec![]);
        if world.is_true(&world.get(&plan, "blockers").await?).await? {
            if world.get(&plan, "manifest").await?.is_none() {
                lines = change(
                    world,
                    Op::Add,
                    &lines,
                    &list(vec![
                        text(""),
                        text("  ✗ Blockers (fix these first, nothing will be changed):"),
                    ]),
                )
                .await?;
            } else {
                lines = change(world, Op::Add, &lines, &list(vec![text(""), { let mut shown_1 = String::new();
shown_1.push_str("  ⚠ Blockers found, but a migration is already in progress on this host (manifest ");
shown_1 += &shown(world, &call(world, "hermes_cli.gateway_migrate:_manifest_path", Args::new([world.get(&plan, "default_home").await?])).await?, ' ', "").await?;
shown_1.push_str(").");
Val::from(shown_1) }, text("    This run RESUMES it and converges anyway — refusing would strand the profiles whose"), text("    gateways an earlier attempt already removed. Fix these afterwards:")])).await?;
            }
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &world.get(&plan, "blockers").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let b = thing_4;
                        all_2.push({
                            let mut shown_5 = String::new();
                            shown_5.push_str("    • ");
                            shown_5 += &shown(world, &b, ' ', "").await?;
                            Val::from(shown_5)
                        });
                    }
                    all_2
                }),
            )
            .await?;
        }
        if world.is_true(&world.get(&plan, "notices").await?).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![text(""), text("  Notices:")]),
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &world.get(&plan, "notices").await?).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let n = thing_8;
                        all_6.push({
                            let mut shown_9 = String::new();
                            shown_9.push_str("    • ");
                            shown_9 += &shown(world, &n, ' ', "").await?;
                            Val::from(shown_9)
                        });
                    }
                    all_6
                }),
            )
            .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.gateway_migrate:_manifest_secondaries`
fn manifest_secondaries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let recs = world
            .call(
                &manifest,
                "get",
                Args::new([text("secondaries"), list(vec![])]),
            )
            .await?;
        if !(world
            .is_instance(&recs, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_1 = true;
                let mut each_3 = Each::of(world, &recs).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let r = thing_4;
                    if !(world.is_instance(&r, &world.name("builtins:dict")?).await?
                        && world
                            .is_true(&world.call(&r, "get", Args::new([text("profile")])).await?)
                            .await?
                        && world
                            .is_true(&world.call(&r, "get", Args::new([text("home")])).await?)
                            .await?)
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(Val::None);
        }
        Ok(recs.clone())
    })
}

/// `hermes_cli.gateway_migrate:_service_from_dict`
fn service_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let service = locals.take("service");
        if world
            .is_instance(&service, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&service, "get", Args::new([text("kind")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &service, &text("kind")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&service, "get", Args::new([text("system")]))
                        .await?]),
                )
                .await?,
            ]));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_recorded_services`
fn recorded_services(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rec = locals.take("rec");
        let recorded = world
            .call(&rec, "get", Args::new([text("services")]))
            .await?;
        if world
            .is_instance(&recorded, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .iterator(&list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(world, &recorded).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let r = thing_6;
                                all_4.push(
                                    call(
                                        world,
                                        "hermes_cli.gateway_migrate:_service_from_dict",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_4
                        }))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let s = thing_3;
                    if !!s.is_none() {
                        continue;
                    }
                    all_1.push(s.clone());
                }
                all_1
            }));
        }
        let service = call(
            world,
            "hermes_cli.gateway_migrate:_service_from_dict",
            Args::new([world
                .call(&rec, "get", Args::new([text("service")]))
                .await?]),
        )
        .await?;
        Ok(if !service.is_none() {
            list(vec![service.clone()])
        } else {
            list(vec![])
        })
    })
}

/// `hermes_cli.gateway_migrate:_recorded_run_as_user`
fn recorded_run_as_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rec = locals.take("rec");
        let user = world
            .call(&rec, "get", Args::new([text("run_as_user")]))
            .await?;
        Ok(
            if world
                .is_instance(&user, &world.name("builtins:str")?)
                .await?
                && world.is_true(&user).await?
            {
                user.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_migrate:_target_from_manifest`
fn target_from_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let recs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.push(
                        world
                            .call(&manifest, "get", Args::new([text("default")]))
                            .await?,
                    );
                    all_4.extend(
                        world
                            .items(&{
                                let first_5 = call(
                                    world,
                                    "hermes_cli.gateway_migrate:_manifest_secondaries",
                                    Args::new([manifest.clone()]),
                                )
                                .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(world.is_instance(&r, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        let target = {
            let mut found_6 = None;
            let mut each_8 = Each::of(world, &recs).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let r = thing_9;
                let mut each_10 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_migrate:_recorded_services",
                        Args::new([r.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let s = thing_11;
                    found_6 = Some(s.clone());
                    break 'search_7;
                }
            }
            match found_6 {
                Some(found_6) => found_6,
                None => Val::None,
            }
        };
        let mut u = Val::None;
        let user = {
            let mut found_12 = None;
            let mut each_14 = Each::of(world, &recs).await?;
            'search_13: while let Some(thing_15) = each_14.next(world).await? {
                let r = thing_15;
                if !(!{
                    u = call(
                        world,
                        "hermes_cli.gateway_migrate:_recorded_run_as_user",
                        Args::new([r.clone()]),
                    )
                    .await?;
                    u.clone()
                }
                .is_none())
                {
                    continue;
                }
                found_12 = Some(u.clone());
                break 'search_13;
            }
            match found_12 {
                Some(found_12) => found_12,
                None => Val::None,
            }
        };
        Ok(Val::tuple([target.clone(), user.clone()]))
    })
}

/// `hermes_cli.gateway_migrate:format_update_warning`
fn format_update_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let auto_blockers = locals.take("auto_blockers");
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push(text("⚠ Your profiles each run their own gateway. A single multiplexed gateway is the recommended"));
            all_1.push(text(
                "  setup, but this install cannot be migrated automatically yet:",
            ));
            all_1.extend(
                world
                    .items(&list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &Val::tuple({
                                let mut all_5 = Vec::new();
                                all_5.extend(
                                    world.items(&world.get(&plan, "blockers").await?).await?,
                                );
                                all_5.extend(world.items(&auto_blockers).await?);
                                all_5
                            }),
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let b = thing_4;
                            all_2.push({
                                let mut shown_6 = String::new();
                                shown_6.push_str("    • ");
                                shown_6 += &shown(world, &b, ' ', "").await?;
                                Val::from(shown_6)
                            });
                        }
                        all_2
                    }))
                    .await?,
            );
            all_1.push({
                let mut shown_7 = String::new();
                shown_7.push_str("  After fixing the above, run:  ");
                shown_7 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            });
            all_1.push(text(
                "  (`hermes update` will migrate automatically once nothing blocks it.)",
            ));
            all_1
        }))
    })
}

/// `hermes_cli.gateway_migrate:_manifest_path`
fn manifest_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        op(
            world,
            Op::Div,
            &default_home,
            &world
                .look_up("hermes_cli.gateway_migrate:MANIFEST_NAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_read_manifest`
fn read_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let path = call(
            world,
            "hermes_cli.gateway_migrate:_manifest_path",
            Args::new([default_home.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = call(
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
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_migrate:_manifest_not_yet_served`
fn manifest_not_yet_served(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let live_served = locals.take("live_served");
        if manifest.is_none() {
            return Ok(Val::Bool(false));
        }
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        let recs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.push(
                        world
                            .call(&manifest, "get", Args::new([text("default")]))
                            .await?,
                    );
                    all_4.extend(
                        world
                            .items(&{
                                let first_5 = call(
                                    world,
                                    "hermes_cli.gateway_migrate:_manifest_secondaries",
                                    Args::new([manifest.clone()]),
                                )
                                .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(world.is_instance(&r, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        let migrated = op(
            world,
            Op::Or,
            &set(world, {
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &recs).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let r = thing_8;
                    if !(!(world
                        .is_true(&world.call(&r, "get", Args::new([text("home")])).await?)
                        .await?)
                        || !(world
                            .is_true(
                                &world
                                    .call(
                                        &profile_is_parked,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "hermes_cli.gateway_migrate:Path",
                                            Args::new([item(world, &r, &text("home")).await?]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    all_6.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_9 =
                                    world.call(&r, "get", Args::new([text("profile")])).await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    text("default")
                                }
                            }]),
                        )
                        .await?,
                    );
                }
                all_6
            })
            .await?,
            &set(world, vec![text("default")]).await?,
        )
        .await?;
        Ok(Val::Bool(
            !(ordered(
                world,
                &migrated,
                &call(
                    world,
                    "builtins:set",
                    Args::new([{
                        let first_10 = live_served.clone();
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
                std::cmp::Ordering::is_le,
            )
            .await?),
        ))
    })
}

/// `hermes_cli.gateway_migrate:_write_manifest`
fn write_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let data = locals.take("data");
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        world
            .call(
                &atomic_json_write,
                "__call__",
                Args::new([
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_manifest_path",
                        Args::new([default_home.clone()]),
                    )
                    .await?,
                    data.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_reconcile_standalone_runtime`
fn reconcile_standalone_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let secondary_names = locals.take("secondary_names");
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let path = op(world, Op::Div, &default_home, &text("gateway_state.json")).await?;
        let runtime = world
            .call(&read_runtime_status, "__call__", Args::new([path.clone()]))
            .await?;
        if runtime.is_none() {
            return Ok(Val::None);
        }
        put_item(world, &runtime, &text("served_profiles"), list(vec![])).await?;
        let platforms = world
            .call(&runtime, "get", Args::new([text("platforms")]))
            .await?;
        if world
            .is_instance(&platforms, &world.name("builtins:dict")?)
            .await?
        {
            let prefixes = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &secondary_names).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        if !world.is_true(&name).await? {
                            continue;
                        }
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &name, ' ', "").await?;
                            shown_4.push_str(":");
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
            put_item(world, &runtime, &text("platforms"), {
                let new_5 = NewDict::default();
                let mut each_6 = Each::of(
                    world,
                    &world.call(&platforms, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let key = part_8;
                    let value = part_9;
                    if !(!(world
                        .is_instance(&key, &world.name("builtins:str")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(&key, "startswith", Args::new([prefixes.clone()]))
                                    .await?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    new_5.put(key.clone(), value.clone());
                }
                new_5.done()
            })
            .await?;
        }
        world
            .call(
                &atomic_json_write,
                "__call__",
                Args::new([path.clone(), runtime.clone()])
                    .with("indent", Val::None)
                    .with("separators", Val::tuple([text(","), text(":")])),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_wait_for_served`
fn wait_for_served(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let expected = locals.take("expected");
        let timeout = locals.take("timeout");
        let recorded_served_profiles = world
            .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let mut served = Val::None;
        while ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_1 = call(
                world,
                "hermes_cli.gateway_migrate:_home_env",
                Args::new([default_home.clone()]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                served = world
                    .call(
                        &recorded_served_profiles,
                        "__call__",
                        Args::new([default_home.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !served.is_none()
                && (ordered(
                    world,
                    &expected,
                    &call(world, "builtins:set", Args::new([served.clone()])).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Ok(served.clone());
            }
            call(world, "time:sleep", Args::new([Val::Float(0.5)])).await?;
        }
        Ok(served.clone())
    })
}

/// `hermes_cli.gateway_migrate:_restart_default`
fn restart_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan_default = locals.take("plan_default");
        let target = locals.take("target");
        let default_home = locals.take("default_home");
        let run_as_user = locals.take("run_as_user");
        let mut kind = Val::None;
        let mut system = Val::None;
        if !world.get(&plan_default, "service").await?.is_none() {
            let [part_1, part_2] =
                unpack(world, &world.get(&plan_default, "service").await?).await?;
            kind = part_1;
            system = part_2;
            call(
                world,
                "hermes_cli.gateway_migrate:_service_op",
                Args::new([
                    kind.clone(),
                    system.clone(),
                    text("restart"),
                    default_home.clone(),
                ]),
            )
            .await?;
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("restarted the default gateway via ");
                shown_3 += &shown(world, &kind, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        if !target.is_none() {
            let [part_4, part_5] = unpack(world, &target).await?;
            kind = part_4;
            system = part_5;
            if world.is_true(&system).await?
                && (equal(
                    world,
                    &run_as_user,
                    &world
                        .look_up("hermes_cli.gateway_migrate:UNKNOWN_ACCOUNT")
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([world
                            .look_up("hermes_cli.gateway_migrate:_UNKNOWN_TARGET_ACCOUNT")
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "hermes_cli.gateway_migrate:_service_op",
                Args::new([
                    kind.clone(),
                    system.clone(),
                    text("install"),
                    default_home.clone(),
                ])
                .with("run_as_user", run_as_user.clone()),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_migrate:_service_op",
                Args::new([
                    kind.clone(),
                    system.clone(),
                    text("start"),
                    default_home.clone(),
                ]),
            )
            .await?;
            return Ok({
                let mut shown_6 = String::new();
                shown_6.push_str("installed and started the default gateway via ");
                shown_6 += &shown(world, &kind, ' ', "").await?;
                Val::from(shown_6)
            });
        }
        let verb = if !world.get(&plan_default, "pid").await?.is_none() {
            text("restarted")
        } else {
            text("started")
        };
        if !world.get(&plan_default, "pid").await?.is_none() {
            call(
                world,
                "hermes_cli.gateway_migrate:_stop_gateway_process",
                Args::new([default_home.clone()]),
            )
            .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_spawn_detached_gateway",
                    Args::new([default_home.clone()]),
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
                    Args::new([text("could not spawn the default gateway (detached)")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &verb, ' ', "").await?;
            shown_7.push_str(" the default gateway (detached; no service manager was in use)");
            Val::from(shown_7)
        })
    })
}

/// `hermes_cli.gateway_migrate:_enable_default_at_boot`
fn enable_default_at_boot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        if world.get(&plan, "default.service").await?.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &world.get(&plan, "default.service").await?).await?;
        let kind = part_1;
        let system = part_2;
        let mut done_3 = block(async {
            call(
                world,
                "hermes_cli.gateway_migrate:_service_op",
                Args::new([
                    kind.clone(),
                    system.clone(),
                    text("enable"),
                    world.get(&plan, "default_home").await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_5 = String::new();
                        shown_5.push_str("default: ");
                        shown_5 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_5)
                    }));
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

/// `hermes_cli.gateway_migrate:_remove_secondary_gateways`
fn remove_secondary_gateways(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let mut kind = Val::None;
        let mut system = Val::None;
        let mut done = Val::None;
        let mut each_1 =
            Each::of(world, &world.get(&plan, "standalone_secondaries").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let p = thing_2;
            let mut each_3 = Each::of(world, &world.get(&p, "services").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                kind = part_5;
                system = part_6;
                call(
                    world,
                    "hermes_cli.gateway_migrate:_service_op",
                    Args::new([
                        kind.clone(),
                        system.clone(),
                        text("stop"),
                        world.get(&p, "home").await?,
                    ]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.gateway_migrate:_service_op",
                    Args::new([
                        kind.clone(),
                        system.clone(),
                        text("uninstall"),
                        world.get(&p, "home").await?,
                    ]),
                )
                .await?;
                done = if equal(world, &kind, &text("s6")).await? {
                    text("parked (down file)")
                } else {
                    text("removed")
                };
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("  ✓ ");
                        shown_7 += &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                        shown_7.push_str(": stopped and ");
                        shown_7 += &shown(world, &done, ' ', "").await?;
                        shown_7.push_str(" its ");
                        shown_7 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.gateway_migrate:_service_label",
                                Args::new([Val::tuple([kind.clone(), system.clone()])]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            }
            if !world.get(&p, "pid").await?.is_none() {
                call(
                    world,
                    "hermes_cli.gateway_migrate:_stop_gateway_process",
                    Args::new([world.get(&p, "home").await?]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("  ✓ ");
                        shown_8 += &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                        shown_8.push_str(": stopped standalone gateway (pid ");
                        shown_8 += &shown(world, &world.get(&p, "pid").await?, ' ', "").await?;
                        shown_8.push_str(")");
                        Val::from(shown_8)
                    }]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_preflight_apply`
fn preflight_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let target = locals.take("target");
        let run_as_user = locals.take("run_as_user");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let require_readable_config_before_write = world
            .look_up("hermes_cli.config:require_readable_config_before_write")
            .await?;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &require_readable_config_before_write,
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Div,
                        &world.get(&plan, "default_home").await?,
                        &text("config.yaml"),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_3 = String::new();
                        shown_3.push_str("default: config.yaml cannot be updated (");
                        shown_3 += &shown(world, &exc, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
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
        let touches_system_unit = {
            let first_8 = Val::Bool(
                equal(
                    world,
                    &target,
                    &Val::tuple([text("systemd"), Val::Bool(true)]),
                )
                .await?,
            );
            if world.is_true(&first_8).await? {
                first_8
            } else {
                Val::Bool({
                    let mut found_4 = false;
                    let mut each_6 =
                        Each::of(world, &world.get(&plan, "standalone_secondaries").await?).await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let p = thing_7;
                        if (world
                            .is_true(&world.get(&p, "has_system_unit").await?)
                            .await?)
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                })
            }
        };
        if world.is_true(&touches_system_unit).await? {
            let mut done_9 = block(async {
                world
                    .call(
                        &gw,
                        "_require_root_for_system_service",
                        Args::new([text("migration")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_10.clone());
                    done_9 = block(async {
                        return Ok(Flow::Return(
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        ));
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if (world.get(&plan, "default.service").await?.is_none())
            && (equal(
                world,
                &target,
                &Val::tuple([text("systemd"), Val::Bool(true)]),
            )
            .await?)
        {
            if equal(
                world,
                &run_as_user,
                &world
                    .look_up("hermes_cli.gateway_migrate:UNKNOWN_ACCOUNT")
                    .await?,
            )
            .await?
            {
                return Ok({
                    let mut shown_11 = String::new();
                    shown_11.push_str("default: ");
                    shown_11 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_migrate:_UNKNOWN_TARGET_ACCOUNT")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_11)
                });
            }
            if !run_as_user.is_none()
                && (call(
                    world,
                    "hermes_cli.gateway_migrate:account_ids",
                    Args::new([run_as_user.clone()]),
                )
                .await?
                .is_none())
            {
                return Ok({
                    let mut shown_12 = String::new();
                    shown_12.push_str("default: the recorded service user '");
                    shown_12 += &shown(world, &run_as_user, ' ', "").await?;
                    shown_12.push_str("' does not exist on this host");
                    Val::from(shown_12)
                });
            }
            let mut user = Val::None;
            let mut group = Val::None;
            let mut done_13 = block(async {
                let [part_14, part_15, part_16, part_17] = unpack(
                    world,
                    &world
                        .call(
                            &gw,
                            "_system_service_identity",
                            Args::new([run_as_user.clone()]),
                        )
                        .await?,
                )
                .await?;
                user = part_14;
                group = part_15;
                let _home = part_16;
                let _uid = part_17;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_13 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_18.clone());
                    done_13 = block(async {
                        return Ok(Flow::Return({
                            let mut shown_19 = String::new();
                            shown_19.push_str("default: ");
                            shown_19 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_19)
                        }));
                    })
                    .await;
                }
            }
            match done_13? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !world.is_true(&group).await? {
                return Ok({
                    let mut shown_20 = String::new();
                    shown_20.push_str("default: ");
                    shown_20 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:unknown_group",
                            Args::new([user.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_20)
                });
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:_resume_target`
fn resume_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&plan, "target_service_kind", Args::default())
                    .await?,
                world
                    .call(&plan, "target_run_as_user", Args::default())
                    .await?,
            ]),
        )
        .await?;
        let target = part_1;
        let run_as_user = part_2;
        if world.get(&plan, "manifest").await?.is_none() {
            return Ok(Val::tuple([target.clone(), run_as_user.clone()]));
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_migrate:_target_from_manifest",
                Args::new([world.get(&plan, "manifest").await?]),
            )
            .await?,
        )
        .await?;
        let m_target = part_3;
        let m_user = part_4;
        Ok(Val::tuple([
            {
                let first_5 = m_target.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    target.clone()
                }
            },
            {
                let first_6 = m_user.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    run_as_user.clone()
                }
            },
        ]))
    })
}

/// `hermes_cli.gateway_migrate:_resume_findings`
fn resume_findings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let target = locals.take("target");
        let run_as_user = locals.take("run_as_user");
        let findings = list({
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&world.get(&plan, "blockers").await?).await?);
            all_1
        });
        let apply_blocker = call(
            world,
            "hermes_cli.gateway_migrate:_preflight_apply",
            Args::new([plan.clone(), target.clone(), run_as_user.clone()]),
        )
        .await?;
        if !apply_blocker.is_none() {
            world
                .call(&findings, "append", Args::new([apply_blocker.clone()]))
                .await?;
        }
        if !world.is_true(&findings).await? {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_2 = Vec::new();
            all_2.push(text("  ⚠ Preflight findings — resuming anyway (this host is mid-migration; refusing would"));
            all_2.push(text(
                "    leave its profiles with no gateway at all). Fix these once it is converged:",
            ));
            all_2.extend(
                world
                    .items(&list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &findings).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let f = thing_5;
                            all_3.push({
                                let mut shown_6 = String::new();
                                shown_6.push_str("    • ");
                                shown_6 += &shown(world, &f, ' ', "").await?;
                                Val::from(shown_6)
                            });
                        }
                        all_3
                    }))
                    .await?,
            );
            all_2
        }))
    })
}

/// `hermes_cli.gateway_migrate:apply_migration`
fn apply_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plan = locals.take("plan");
        let served_wait = locals.take("served_wait");
        if world
            .is_true(&world.get(&plan, "already_multiplexed").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("✓ Already multiplexed — nothing to do.")]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_migrate:_resume_target",
                Args::new([plan.clone()]),
            )
            .await?,
        )
        .await?;
        let target = part_1;
        let run_as_user = part_2;
        let mut manifest = world.get(&plan, "manifest").await?;
        if !manifest.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  ↻ resuming the migration recorded in ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_manifest_path",
                            Args::new([world.get(&plan, "default_home").await?]),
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
                "hermes_cli.gateway_migrate:_print",
                Args::new([call(
                    world,
                    "hermes_cli.gateway_migrate:_resume_findings",
                    Args::new([plan.clone(), target.clone(), run_as_user.clone()]),
                )
                .await?]),
            )
            .await?;
            let enable_failure = call(
                world,
                "hermes_cli.gateway_migrate:_enable_default_at_boot",
                Args::new([plan.clone()]),
            )
            .await?;
            if !enable_failure.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  ⚠ ");
                        shown_4 += &shown(world, &enable_failure, ' ', "").await?;
                        shown_4.push_str(" — resuming anyway");
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            }
        } else {
            if world.is_true(&world.get(&plan, "blocked").await?).await? {
                call(
                    world,
                    "hermes_cli.gateway_migrate:_print",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        all_5.push(text("✗ Migration refused:"));
                        all_5.extend(
                            world
                                .items(&list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 =
                                        Each::of(world, &world.get(&plan, "blockers").await?)
                                            .await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let b = thing_8;
                                        all_6.push({
                                            let mut shown_9 = String::new();
                                            shown_9.push_str("  • ");
                                            shown_9 += &shown(world, &b, ' ', "").await?;
                                            Val::from(shown_9)
                                        });
                                    }
                                    all_6
                                }))
                                .await?,
                        );
                        all_5
                    })]),
                )
                .await?;
                return Ok(Val::Bool(false));
            }
            let blocker = {
                let first_10 = call(
                    world,
                    "hermes_cli.gateway_migrate:_preflight_apply",
                    Args::new([plan.clone(), target.clone(), run_as_user.clone()]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_enable_default_at_boot",
                        Args::new([plan.clone()]),
                    )
                    .await?
                }
            };
            if !blocker.is_none() {
                call(
                    world,
                    "hermes_cli.gateway_migrate:_print",
                    Args::new([list(vec![
                        text("✗ Migration refused before changing anything:"),
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("  • ");
                            shown_11 += &shown(world, &blocker, ' ', "").await?;
                            Val::from(shown_11)
                        },
                    ])]),
                )
                .await?;
                return Ok(Val::Bool(false));
            }
            manifest = {
                let new_12 = NewDict::default();
                new_12.put(text("version"), Val::Int(1));
                new_12.put(
                    text("migrated_at"),
                    call(
                        world,
                        "time:strftime",
                        Args::new([text("%Y-%m-%dT%H:%M:%S%z")]),
                    )
                    .await?,
                );
                new_12.put(
                    text("flag_was"),
                    world.get(&plan, "multiplex_flag_on").await?,
                );
                new_12.put(
                    text("default"),
                    world
                        .call(
                            &world.get(&plan, "default").await?,
                            "to_dict",
                            Args::default(),
                        )
                        .await?,
                );
                new_12.put(
                    text("secondaries"),
                    list({
                        let mut all_13 = Vec::new();
                        let mut each_14 =
                            Each::of(world, &world.get(&plan, "standalone_secondaries").await?)
                                .await?;
                        while let Some(thing_15) = each_14.next(world).await? {
                            let p = thing_15;
                            all_13.push(world.call(&p, "to_dict", Args::default()).await?);
                        }
                        all_13
                    }),
                );
                new_12.done()
            };
            call(
                world,
                "hermes_cli.gateway_migrate:_write_manifest",
                Args::new([world.get(&plan, "default_home").await?, manifest.clone()]),
            )
            .await?;
        }
        let mut done_16 = block(async {
            call(
                world,
                "hermes_cli.gateway_migrate:_write_multiplex_flag",
                Args::new([world.get(&plan, "default_home").await?, Val::Bool(true)]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_17 = String::new();
                    shown_17.push_str("  ✓ default: gateway.multiplex_profiles: true (");
                    shown_17 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&plan, "default_home").await?,
                            &text("config.yaml"),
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
            .await?;
            call(
                world,
                "hermes_cli.gateway_migrate:_remove_secondary_gateways",
                Args::new([plan.clone()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_18 = String::new();
                    shown_18.push_str("  ✓ ");
                    shown_18 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_restart_default",
                            Args::new([
                                world.get(&plan, "default").await?,
                                target.clone(),
                                world.get(&plan, "default_home").await?,
                            ])
                            .with("run_as_user", run_as_user.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_18)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_16 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_19.clone());
                done_16 = block(async {
call(world, "hermes_cli.gateway_migrate:_print", Args::new([list(vec![{ let mut shown_20 = String::new();
shown_20.push_str("  ✗ migration failed (");
shown_20 += &shown(world, &exc, ' ', "").await?;
shown_20.push_str(")");
Val::from(shown_20) }, text("  ↩ Restoring one host gateway so this host is not left without one...")])])).await?;
let rolled_back = call(world, "hermes_cli.gateway_migrate:rollback_migration", Args::new([world.get(&plan, "default_home").await?])).await?;
if !world.is_true(&rolled_back).await? {
call(world, "builtins:print", Args::new([{ let mut shown_21 = String::new();
shown_21.push_str("  Re-run ");
shown_21 += &shown(world, &world.look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND").await?, ' ', "").await?;
shown_21.push_str(" to resume from the manifest.");
Val::from(shown_21) }])).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_16? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let expected = world.get(&plan, "expected_served_names").await?;
        let served = call(
            world,
            "hermes_cli.gateway_migrate:_wait_for_served",
            Args::new([
                world.get(&plan, "default_home").await?,
                expected.clone(),
                served_wait.clone(),
            ]),
        )
        .await?;
        if !served.is_none()
            && (ordered(
                world,
                &expected,
                &call(world, "builtins:set", Args::new([served.clone()])).await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_migrate:_manifest_path",
                        Args::new([world.get(&plan, "default_home").await?]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "hermes_cli.gateway_migrate:_print",
                Args::new([list({
                    let mut all_22 = Vec::new();
                    all_22.push(text(""));
                    all_22.push({
                        let mut shown_23 = String::new();
                        shown_23.push_str("✓ Migrated: the default gateway now serves ");
                        shown_23 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([served.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str(" profiles: ");
                        shown_23 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([served.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_23)
                    });
                    all_22.extend(
                        world
                            .items(&list({
                                let mut all_24 = Vec::new();
                                let mut each_25 =
                                    Each::of(world, &world.get(&plan, "notices").await?).await?;
                                while let Some(thing_26) = each_25.next(world).await? {
                                    let n = thing_26;
                                    all_24.push({
                                        let mut shown_27 = String::new();
                                        shown_27.push_str("  • ");
                                        shown_27 += &shown(world, &n, ' ', "").await?;
                                        Val::from(shown_27)
                                    });
                                }
                                all_24
                            }))
                            .await?,
                    );
                    all_22
                })]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let missing = call(
            world,
            "builtins:sorted",
            Args::new([op(
                world,
                Op::Sub,
                &expected,
                &call(
                    world,
                    "builtins:set",
                    Args::new([{
                        let first_28 = served.clone();
                        if world.is_true(&first_28).await? {
                            first_28
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            )
            .await?]),
        )
        .await?;
        call(world, "hermes_cli.gateway_migrate:_print", Args::new([list(vec![text(""), { let mut shown_29 = String::new();
shown_29.push_str("⚠ Migration applied, but the default gateway has not confirmed serving: ");
shown_29 += &shown(world, &world.call(&text(", "), "join", Args::new([missing.clone()])).await?, ' ', "").await?;
Val::from(shown_29) }, text("  Check `hermes gateway status` and the gateway log; the flag and manifest are in place."), { let mut shown_30 = String::new();
shown_30.push_str("  Re-run ");
shown_30 += &shown(world, &world.look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND").await?, ' ', "").await?;
shown_30.push_str(" once it is healthy — it resumes from the manifest.");
Val::from(shown_30) }])])).await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_migrate:_wait_for_live_gateway`
fn wait_for_live_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let timeout = locals.take("timeout");
        call(
            world,
            "hermes_cli.gateway_migrate:poll_until",
            Args::new([
                world.closure(
                    "hermes_cli.gateway_migrate:_wait_for_live_gateway.<locals>.<lambda>",
                    &[],
                    wait_for_live_gateway_lambda,
                    vec![],
                    &[("home", &home)],
                ),
                timeout.clone(),
                Val::Float(0.5),
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_migrate:_wait_for_live_gateway.<locals>.<lambda>`
fn wait_for_live_gateway_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        Ok(call(
            world,
            "hermes_cli.gateway_migrate:_live_gateway_pid",
            Args::new([home.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.gateway_migrate:rollback_migration`
fn rollback_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut default_home = locals.take("default_home");
        default_home = {
            let first_1 = default_home.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_migrate:_default_home",
                    Args::default(),
                )
                .await?
            }
        };
        let manifest = call(
            world,
            "hermes_cli.gateway_migrate:_read_manifest",
            Args::new([default_home.clone()]),
        )
        .await?;
        if manifest.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("✗ No migration manifest at ");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_manifest_path",
                            Args::new([default_home.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("; nothing to restore.");
                    Val::from(shown_2)
                }]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let incomplete = {
            let mut shown_3 = String::new();
            shown_3.push_str("⚠ Compensation incomplete; manifest kept at ");
            shown_3 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_manifest_path",
                    Args::new([default_home.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(".\n  Re-run ");
            shown_3 += &shown(
                world,
                &world
                    .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(" — it resumes from the manifest.");
            Val::from(shown_3)
        };
        let secondaries = call(
            world,
            "hermes_cli.gateway_migrate:_manifest_secondaries",
            Args::new([manifest.clone()]),
        )
        .await?;
        if secondaries.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("✗ Malformed secondary records in ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_manifest_path",
                            Args::new([default_home.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str("; fix or delete the manifest.");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let mut exc = Val::None;
        let mut done_5 = block(async {
            call(
                world,
                "hermes_cli.gateway_migrate:_write_multiplex_flag",
                Args::new([
                    default_home.clone(),
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &manifest,
                                "get",
                                Args::new([text("flag_was"), Val::Bool(false)]),
                            )
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("  ✓ default: gateway.multiplex_profiles restored")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_6.clone());
                done_5 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str(
                                "  ✗ default: could not restore gateway.multiplex_profiles (",
                            );
                            shown_7 += &shown(world, &exc, ' ', "").await?;
                            shown_7.push_str(")");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                    call(world, "builtins:print", Args::new([incomplete.clone()])).await?;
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
        let default_rec = world
            .call(&manifest, "get", Args::new([text("default")]))
            .await?;
        let default_gw = call(
            world,
            "hermes_cli.gateway_migrate:ProfileGateway",
            Args::new([text("default"), default_home.clone()])
                .with(
                    "pid",
                    call(
                        world,
                        "hermes_cli.gateway_migrate:_own_gateway_pid",
                        Args::new([
                            default_home.clone(),
                            call(
                                world,
                                "hermes_cli.gateway_migrate:_host_gateway_owner",
                                Args::default(),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .with("services", {
                    let first_8 = if world
                        .is_instance(&default_rec, &world.name("builtins:dict")?)
                        .await?
                    {
                        call(
                            world,
                            "hermes_cli.gateway_migrate:_recorded_services",
                            Args::new([default_rec.clone()]),
                        )
                        .await?
                    } else {
                        list(vec![])
                    };
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        call(
                            world,
                            "hermes_cli.gateway_migrate:_installed_services",
                            Args::new([default_home.clone()]),
                        )
                        .await?
                    }
                }),
        )
        .await?;
        let names = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &secondaries).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let rec = thing_11;
                all_9.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &rec, &text("profile")).await?]),
                    )
                    .await?,
                );
            }
            all_9
        });
        let mut done_12 = block(async {
            call(
                world,
                "hermes_cli.gateway_migrate:_reconcile_standalone_runtime",
                Args::new([
                    default_home.clone(),
                    call(world, "builtins:set", Args::new([names.clone()])).await?,
                ]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("  ✓ default: cleared multiplex-owned runtime status")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_12 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_13.clone());
                done_12 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_14 = String::new();
                            shown_14.push_str(
                                "  ✗ default: could not clear multiplex-owned runtime status (",
                            );
                            shown_14 += &shown(world, &exc, ' ', "").await?;
                            shown_14.push_str(")");
                            Val::from(shown_14)
                        }]),
                    )
                    .await?;
                    call(world, "builtins:print", Args::new([incomplete.clone()])).await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_12? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(&world.get(&default_gw, "has_gateway").await?)
            .await?)
            && !({
                let mut found_16 = false;
                let mut each_18 = Each::of(world, &secondaries).await?;
                'search_17: while let Some(thing_19) = each_18.next(world).await? {
                    let rec = thing_19;
                    if (world
                        .is_true(&world.call(&rec, "get", Args::new([text("pid")])).await?)
                        .await?
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.gateway_migrate:_recorded_services",
                                    Args::new([rec.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        found_16 = true;
                        break 'search_17;
                    }
                }
                found_16
            })
        {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_migrate:_manifest_path",
                        Args::new([default_home.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("✓ Nothing was running before this attempt (");
                    shown_15 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_migrate:_NOTHING_RECORDED")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_15.push_str("); the flag is restored.");
                    Val::from(shown_15)
                }]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let [part_20, part_21] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_migrate:_target_from_manifest",
                Args::new([manifest.clone()]),
            )
            .await?,
        )
        .await?;
        let target = part_20;
        let run_as_user = part_21;
        let mut done_22 = block(async {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("  ✓ ");
                    shown_23 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:_restart_default",
                            Args::new([default_gw.clone(), target.clone(), default_home.clone()])
                                .with("run_as_user", run_as_user.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_23)
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_24) = &done_22 {
            let error_24 = error_24.clone();
            if takes(world, &error_24, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_24.clone());
                done_22 = block(async {
call(world, "builtins:print", Args::new([{ let mut shown_25 = String::new();
shown_25.push_str("  ✗ default: could not bring the host gateway back up via the recorded service manager (");
shown_25 += &shown(world, &exc, ' ', "").await?;
shown_25.push_str("); falling back to a detached gateway");
Val::from(shown_25) }])).await?;
let mut spawned = Val::None;
let mut done_26 = block(async {
spawned = call(world, "hermes_cli.gateway_migrate:_spawn_detached_gateway", Args::new([default_home.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_27) = &done_26 {
let error_27 = error_27.clone();
if takes(world, &error_27, &world.name("builtins:Exception")?).await? {
let spawn_exc = Val::from(error_27.clone());
done_26 = block(async {
call(world, "builtins:print", Args::new([{ let mut shown_28 = String::new();
shown_28.push_str("  ✗ default: the detached fallback also failed (");
shown_28 += &shown(world, &spawn_exc, ' ', "").await?;
shown_28.push_str(")");
Val::from(shown_28) }])).await?;
spawned = Val::Bool(false);
Ok(Flow::Next)
}).await;
}
}
match done_26? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if !world.is_true(&spawned).await? {
call(world, "builtins:print", Args::new([incomplete.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "builtins:print", Args::new([text("  ✓ default: started the host gateway detached (no service manager)")])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_22? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let live = call(
            world,
            "hermes_cli.gateway_migrate:_wait_for_live_gateway",
            Args::new([
                default_home.clone(),
                world
                    .look_up("hermes_cli.gateway_migrate:_COMPENSATOR_WAIT_SECONDS")
                    .await?,
            ]),
        )
        .await?;
        if live.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_29 = String::new();
                    shown_29
                        .push_str("  ✗ default: no gateway confirmed serving this host within ");
                    shown_29 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_migrate:_COMPENSATOR_WAIT_SECONDS")
                            .await?,
                        ' ',
                        ".0f",
                    )
                    .await?;
                    shown_29.push_str("s (check `hermes gateway status` and the gateway log)");
                    Val::from(shown_29)
                }]),
            )
            .await?;
            call(world, "builtins:print", Args::new([incomplete.clone()])).await?;
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &call(
                    world,
                    "hermes_cli.gateway_migrate:_manifest_path",
                    Args::new([default_home.clone()]),
                )
                .await?,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_30 = String::new();
                shown_30.push_str("✓ Compensated: one host gateway is running again (pid ");
                shown_30 += &shown(world, &live, ' ', "").await?;
                shown_30.push_str(") on the recorded flag.");
                Val::from(shown_30)
            }]),
        )
        .await?;
        if world.is_true(&names).await? {
            call(world, "builtins:print", Args::new([{ let mut shown_31 = String::new();
shown_31.push_str("  Per-profile gateways this attempt had already removed: ");
shown_31 += &shown(world, &world.call(&text(", "), "join", Args::new([names.clone()])).await?, ' ', "").await?;
shown_31.push_str(". They are NOT reinstalled — one gateway per host is the only supported topology — and the host gateway serves them as soon as it multiplexes.\n  Run ");
shown_31 += &shown(world, &world.look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND").await?, ' ', "").await?;
shown_31.push_str(" to finish converging.");
Val::from(shown_31) }])).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_migrate:_host_supports_migration`
fn host_supports_migration(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = world.look_up("hermes_cli.gateway").await?;
        if !(world
            .is_true(
                &world
                    .call(&gw, "_running_under_s6", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let named_slot_name = world
            .look_up("hermes_cli.gateway_multiplex_s6:named_slot_name")
            .await?;
        let s6servicemanager = world
            .look_up("hermes_cli.service_manager:S6ServiceManager")
            .await?;
        let scandir = world
            .get(
                &world
                    .call(&s6servicemanager, "__call__", Args::default())
                    .await?,
                "scandir",
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &scandir,
                            &world
                                .call(&named_slot_name, "__call__", Args::new([text("default")]))
                                .await?,
                        )
                        .await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("s6-supervised container without a root gateway slot (");
                shown_1 += &shown(
                    world,
                    &op(
                        world,
                        Op::Div,
                        &scandir,
                        &world
                            .call(&named_slot_name, "__call__", Args::new([text("default")]))
                            .await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("); the container's boot registers it — restart the container.");
                Val::from(shown_1)
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:cmd_migrate`
fn cmd_migrate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("backends"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            if {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_migrate:_BACKEND_FLAGS")
                        .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let flag = thing_4;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([args_.clone(), flag.clone(), Val::None]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            } {
                let cmd_backends = world
                    .look_up("hermes_cli.gateway_migrate_backends_apply:cmd_backends")
                    .await?;
                world
                    .call(&cmd_backends, "__call__", Args::new([args_.clone()]))
                    .await?;
                return Ok(Val::None);
            }
            let cmd_backends_report = world
                .look_up("hermes_cli.gateway_migrate_backends:cmd_backends_report")
                .await?;
            world
                .call(&cmd_backends_report, "__call__", Args::new([args_.clone()]))
                .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("✗ --json is only supported with --backends.")])
                    .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(2)])).await?;
        }
        if {
            let mut found_5 = false;
            let mut each_7 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.gateway_migrate:_BACKEND_FLAGS")
                    .await?,
            )
            .await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let flag = thing_8;
                if (world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), flag.clone(), Val::None]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        } {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "✗ --apply/--restore/--status and their options go with --backends.",
                )])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(2)])).await?;
        }
        let reason = call(
            world,
            "hermes_cli.gateway_migrate:_host_supports_migration",
            Args::default(),
        )
        .await?;
        if world.is_true(&reason).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("✗ ");
                    shown_9 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let plan = call(
            world,
            "hermes_cli.gateway_migrate:build_migration_plan",
            Args::default(),
        )
        .await?;
        let dry_run = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("dry_run"), Val::Bool(false)]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_migrate:_print",
            Args::new([call(
                world,
                "hermes_cli.gateway_migrate:format_plan",
                Args::new([plan.clone()]).with("dry_run", dry_run.clone()),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&dry_run).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(&world.get(&plan, "already_multiplexed").await?)
            .await?
        {
            return Ok(Val::None);
        }
        if (world.get(&plan, "manifest").await?.is_none())
            && (world.is_true(&world.get(&plan, "blocked").await?).await?
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&plan, "profiles").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_lt,
                )
                .await?))
        {
            call(
                world,
                "sys:exit",
                Args::new([
                    if world.is_true(&world.get(&plan, "blocked").await?).await? {
                        Val::Int(1)
                    } else {
                        Val::Int(0)
                    },
                ]),
            )
            .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("yes"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
                .await?
        {
            let prompt_yes_no = world.look_up("hermes_cli.setup:prompt_yes_no").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &prompt_yes_no,
                            "__call__",
                            Args::new([text("Apply this migration now?"), Val::Bool(true)]),
                        )
                        .await?,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("Aborted; nothing changed.")]),
                )
                .await?;
                return Ok(Val::None);
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "sys:exit",
            Args::new([
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.gateway_migrate:apply_migration",
                            Args::new([plan.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    Val::Int(0)
                } else {
                    Val::Int(1)
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_migrate:maybe_auto_migrate_after_update`
fn maybe_auto_migrate_after_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let restart_pending = locals.take("restart_pending");
        let auto_migration_blockers = world
            .look_up("hermes_cli.gateway_migrate_guards:auto_migration_blockers")
            .await?;
        let auto_migration_opted_out = world
            .look_up("hermes_cli.gateway_migrate_guards:auto_migration_opted_out")
            .await?;
        if (!call(
            world,
            "hermes_cli.gateway_migrate:_host_supports_migration",
            Args::default(),
        )
        .await?
        .is_none())
            || world
                .is_true(
                    &world
                        .call(
                            &auto_migration_opted_out,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.gateway_migrate:_default_home",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let plan = call(
            world,
            "hermes_cli.gateway_migrate:build_migration_plan",
            Args::default(),
        )
        .await?;
        if world
            .is_true(&world.get(&plan, "already_multiplexed").await?)
            .await?
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&plan, "profiles").await?]),
                )
                .await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let resuming = Val::Bool(!world.get(&plan, "manifest").await?.is_none());
        if !(world
            .is_true(&world.get(&plan, "standalone_secondaries").await?)
            .await?)
            && !world.is_true(&resuming).await?
        {
            return Ok(Val::None);
        }
        let masked_default_unit = world
            .look_up("hermes_cli.gateway_migrate_guards:masked_default_unit")
            .await?;
        let masked = if world.is_true(&resuming).await? {
            Val::None
        } else {
            world
                .call(
                    &masked_default_unit,
                    "__call__",
                    Args::new([world.get(&plan, "default_home").await?]),
                )
                .await?
        };
        if !masked.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str(
                        "\n  ℹ Per-profile gateways kept: the default gateway unit is masked (",
                    );
                    shown_1 += &shown(world, &masked, ' ', "").await?;
                    shown_1.push_str(").\n    Unmask it and run ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" to fold them into one gateway.");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::default()).await?;
        let auto_blockers = world
            .call(
                &auto_migration_blockers,
                "__call__",
                Args::new([plan.clone()]),
            )
            .await?;
        if !world.is_true(&resuming).await?
            && (world.is_true(&world.get(&plan, "blocked").await?).await?
                || world.is_true(&auto_blockers).await?)
        {
            let warning = call(
                world,
                "hermes_cli.gateway_migrate:format_update_warning",
                Args::new([plan.clone(), auto_blockers.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.gateway_migrate:_print",
                Args::new([warning.clone()]),
            )
            .await?;
            return world
                .call(&text("\n"), "join", Args::new([warning.clone()]))
                .await;
        }
        if world.is_true(&restart_pending).await? {
            call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("  ℹ Multiplex migration check deferred while a gateway restart is pending. A later update will check again, or run `");
shown_2 += &shown(world, &world.look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND").await?, ' ', "").await?;
shown_2.push_str("` once idle.");
Val::from(shown_2) }])).await?;
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "→ Migrating per-profile gateways onto one multiplexed default gateway...",
            )]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_migrate:_print",
            Args::new([call(
                world,
                "hermes_cli.gateway_migrate:format_plan",
                Args::new([plan.clone()]).with("dry_run", Val::Bool(false)),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_migrate:apply_migration",
            Args::new([plan.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.is_default",
        profile_gateway_is_default
    ),
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.service",
        profile_gateway_service
    ),
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.has_gateway",
        profile_gateway_has_gateway
    ),
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.has_system_unit",
        profile_gateway_has_system_unit
    ),
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.service_label",
        profile_gateway_service_label
    ),
    code!(
        "hermes_cli.gateway_migrate:ProfileGateway.to_dict",
        profile_gateway_to_dict
    ),
    code!("hermes_cli.gateway_migrate:_service_label", service_label),
    code!("hermes_cli.gateway_migrate:_remove_verb", remove_verb),
    code!("hermes_cli.gateway_migrate:_service_dict", service_dict),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.secondaries",
        migration_plan_secondaries
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.default",
        migration_plan_default
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.already_multiplexed",
        migration_plan_already_multiplexed
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.standalone_secondaries",
        migration_plan_standalone_secondaries
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.expected_served_names",
        migration_plan_expected_served_names
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.blocked",
        migration_plan_blocked
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.target_service_kind",
        migration_plan_target_service_kind
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.target_run_as_user",
        migration_plan_target_run_as_user
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.to_dict",
        migration_plan_to_dict
    ),
    code!(
        "hermes_cli.gateway_migrate:MigrationPlan.eligible_for_migration",
        migration_plan_eligible_for_migration
    ),
    code!("hermes_cli.gateway_migrate:_home_env", home_env),
    code!("hermes_cli.gateway_migrate:_default_home", default_home),
    code!("hermes_cli.gateway_migrate:_profile_homes", profile_homes),
    code!(
        "hermes_cli.gateway_migrate:_live_gateway_pid",
        live_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_migrate:_host_gateway_owner",
        host_gateway_owner
    ),
    code!(
        "hermes_cli.gateway_migrate:_own_gateway_pid",
        own_gateway_pid
    ),
    code!(
        "hermes_cli.gateway_migrate:_gateway_identity",
        gateway_identity
    ),
    code!(
        "hermes_cli.gateway_migrate:_installed_services",
        installed_services
    ),
    code!(
        "hermes_cli.gateway_migrate:_windows_task_installed",
        windows_task_installed
    ),
    code!(
        "hermes_cli.gateway_migrate:_systemd_service_user",
        systemd_service_user
    ),
    code!("hermes_cli.gateway_migrate:_service_op", service_op),
    code!(
        "hermes_cli.gateway_migrate:_stop_gateway_process",
        stop_gateway_process
    ),
    code!("hermes_cli.gateway_migrate:_s6_slot_op", s6_slot_op),
    code!(
        "hermes_cli.gateway_migrate:_spawn_detached_gateway",
        spawn_detached_gateway
    ),
    code!(
        "hermes_cli.gateway_migrate:_read_multiplex_flag",
        read_multiplex_flag
    ),
    code!(
        "hermes_cli.gateway_migrate:set_multiplex_flag",
        set_multiplex_flag
    ),
    code!(
        "hermes_cli.gateway_migrate:_write_multiplex_flag",
        write_multiplex_flag
    ),
    code!(
        "hermes_cli.gateway_migrate:_profile_gateway_config",
        profile_gateway_config
    ),
    code!(
        "hermes_cli.gateway_migrate:_multiplex_read_mode",
        multiplex_read_mode
    ),
    code!(
        "hermes_cli.gateway_migrate:_credential_probe",
        credential_probe
    ),
    code!(
        "hermes_cli.gateway_migrate:_credential_claims",
        credential_claims
    ),
    code!(
        "hermes_cli.gateway_migrate:_credential_key_names",
        credential_key_names
    ),
    code!(
        "hermes_cli.gateway_migrate:_ExclusiveClaims.__init__",
        exclusive_claims_init
    ),
    code!(
        "hermes_cli.gateway_migrate:_ExclusiveClaims.claims",
        exclusive_claims_claims
    ),
    code!(
        "hermes_cli.gateway_migrate:_ExclusiveClaims.parking_owner",
        exclusive_claims_parking_owner
    ),
    code!(
        "hermes_cli.gateway_migrate:duplicate_credential_lines",
        duplicate_credential_lines
    ),
    code!(
        "hermes_cli.gateway_migrate:duplicate_credential_findings",
        duplicate_credential_findings
    ),
    code!(
        "hermes_cli.gateway_migrate:_check_duplicate_credentials",
        check_duplicate_credentials
    ),
    code!(
        "hermes_cli.gateway_migrate:platform_serves_profile_prefix",
        platform_serves_profile_prefix
    ),
    code!(
        "hermes_cli.gateway_migrate:_serves_profile_prefix",
        serves_profile_prefix
    ),
    code!("hermes_cli.gateway_migrate:_listener_url", listener_url),
    code!(
        "hermes_cli.gateway_migrate:_check_secondary_port_binders",
        check_secondary_port_binders
    ),
    code!(
        "hermes_cli.gateway_migrate:_load_profile_configs",
        load_profile_configs
    ),
    code!(
        "hermes_cli.gateway_migrate:build_migration_plan",
        build_migration_plan
    ),
    code!("hermes_cli.gateway_migrate:_print", print),
    code!(
        "hermes_cli.gateway_migrate:_signalled_gateways",
        signalled_gateways
    ),
    code!("hermes_cli.gateway_migrate:format_plan", format_plan),
    code!("hermes_cli.gateway_migrate:_plan_tail", plan_tail),
    code!(
        "hermes_cli.gateway_migrate:_manifest_secondaries",
        manifest_secondaries
    ),
    code!(
        "hermes_cli.gateway_migrate:_service_from_dict",
        service_from_dict
    ),
    code!(
        "hermes_cli.gateway_migrate:_recorded_services",
        recorded_services
    ),
    code!(
        "hermes_cli.gateway_migrate:_recorded_run_as_user",
        recorded_run_as_user
    ),
    code!(
        "hermes_cli.gateway_migrate:_target_from_manifest",
        target_from_manifest
    ),
    code!(
        "hermes_cli.gateway_migrate:format_update_warning",
        format_update_warning
    ),
    code!("hermes_cli.gateway_migrate:_manifest_path", manifest_path),
    code!("hermes_cli.gateway_migrate:_read_manifest", read_manifest),
    code!(
        "hermes_cli.gateway_migrate:_manifest_not_yet_served",
        manifest_not_yet_served
    ),
    code!("hermes_cli.gateway_migrate:_write_manifest", write_manifest),
    code!(
        "hermes_cli.gateway_migrate:_reconcile_standalone_runtime",
        reconcile_standalone_runtime
    ),
    code!(
        "hermes_cli.gateway_migrate:_wait_for_served",
        wait_for_served
    ),
    code!(
        "hermes_cli.gateway_migrate:_restart_default",
        restart_default
    ),
    code!(
        "hermes_cli.gateway_migrate:_enable_default_at_boot",
        enable_default_at_boot
    ),
    code!(
        "hermes_cli.gateway_migrate:_remove_secondary_gateways",
        remove_secondary_gateways
    ),
    code!(
        "hermes_cli.gateway_migrate:_preflight_apply",
        preflight_apply
    ),
    code!("hermes_cli.gateway_migrate:_resume_target", resume_target),
    code!(
        "hermes_cli.gateway_migrate:_resume_findings",
        resume_findings
    ),
    code!(
        "hermes_cli.gateway_migrate:apply_migration",
        apply_migration
    ),
    code!(
        "hermes_cli.gateway_migrate:_wait_for_live_gateway",
        wait_for_live_gateway
    ),
    code!(
        "hermes_cli.gateway_migrate:rollback_migration",
        rollback_migration
    ),
    code!(
        "hermes_cli.gateway_migrate:_host_supports_migration",
        host_supports_migration
    ),
    code!("hermes_cli.gateway_migrate:cmd_migrate", cmd_migrate),
    code!(
        "hermes_cli.gateway_migrate:maybe_auto_migrate_after_update",
        maybe_auto_migrate_after_update
    ),
];
