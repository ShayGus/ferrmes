//! `hermes_cli.gateway_service_owner` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_service_owner:pinned_home`
fn pinned_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition_path = locals.take("definition_path");
        if equal(
            world,
            &world.get(&definition_path, "suffix").await?,
            &text(".plist"),
        )
        .await?
        {
            let mut data = Val::None;
            let mut done_1 = block(async {
                let scope_2 = world
                    .call(&definition_path, "open", Args::new([text("rb")]))
                    .await?;
                let entered_4 = enter(world, &scope_2).await?;
                let done_3 = block(async {
                    let fh = entered_4;
                    data = call(world, "plistlib:load", Args::new([fh.clone()])).await?;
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
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                        world
                            .look_up("hermes_cli.gateway_service_owner:ExpatError")
                            .await?,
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
            let env = if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&data, "get", Args::new([text("EnvironmentVariables")]))
                    .await?
            } else {
                Val::None
            };
            let value = if world
                .is_instance(&env, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&env, "get", Args::new([text("HERMES_HOME")]))
                    .await?
            } else {
                Val::None
            };
            return Ok(if !value.is_none() {
                {
                    let first_6 = world
                        .call(
                            &call(world, "builtins:str", Args::new([value.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        Val::None
                    }
                }
            } else {
                Val::None
            });
        }
        let gw = world.look_up("hermes_cli.gateway").await?;
        world
            .call(
                &gw,
                "_hermes_home_pinned_by_unit",
                Args::new([definition_path.clone()]),
            )
            .await
    })
}

/// `hermes_cli.gateway_service_owner:_resolve`
fn resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.gateway_service_owner:Path",
                                    Args::new([raw.clone()]),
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
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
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

/// `hermes_cli.gateway_service_owner:service_home_for_unit`
fn service_home_for_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let system = locals.take("system");
        let gw = world.look_up("hermes_cli.gateway").await?;
        if !world.is_true(&system).await? {
            return world.call(&gw, "get_hermes_home", Args::default()).await;
        }
        if !(world
            .is_true(
                &world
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
                    .await?,
            )
            .await?)
        {
            let pinned = if world
                .is_true(&world.call(&unit_path, "exists", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.gateway_service_owner:pinned_home",
                    Args::new([unit_path.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            return Ok(if world.is_true(&pinned).await? {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_service_owner:Path",
                            Args::new([pinned.clone()]),
                        )
                        .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?
            } else {
                world.call(&gw, "get_hermes_home", Args::default()).await?
            });
        }
        let user = world
            .call(
                &gw,
                "_read_systemd_user_from_unit",
                Args::new([unit_path.clone()]),
            )
            .await?;
        if !world.is_true(&user).await? {
            return world.call(&gw, "get_hermes_home", Args::default()).await;
        }
        let mut home_dir = Val::None;
        let mut done_1 = block(async {
            home_dir = item(
                world,
                &world
                    .call(
                        &gw,
                        "_system_service_identity",
                        Args::default().with("run_as_user", user.clone()),
                    )
                    .await?,
                &Val::Int(2),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world.call(&gw, "get_hermes_home", Args::default()).await?,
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
        call(
            world,
            "hermes_cli.gateway_service_owner:Path",
            Args::new([world
                .call(
                    &gw,
                    "_hermes_home_for_target_user",
                    Args::new([home_dir.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_owner:definition_belongs_to_home`
fn definition_belongs_to_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition_path = locals.take("definition_path");
        let home = locals.take("home");
        let action = locals.take("action");
        if !(world
            .is_true(
                &world
                    .call(&definition_path, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let raw = call(
            world,
            "hermes_cli.gateway_service_owner:pinned_home",
            Args::new([definition_path.clone()]),
        )
        .await?;
        if raw.is_none()
            || (equal(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_service_owner:_resolve",
                    Args::new([raw.clone()]),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.gateway_service_owner:_resolve",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✗ Refusing to ");
                shown_1 += &shown(world, &action, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(world, &definition_path, ' ', "").await?;
                shown_1.push_str(": it runs HERMES_HOME=");
                shown_1 += &shown(world, &raw, ' ', "").await?;
                shown_1.push_str(", but this process has HERMES_HOME=");
                shown_1 += &shown(world, &home, ' ', "").await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("  That file is another install's gateway. Use that install, or pass --force-unit-path")])).await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  to `hermes gateway install` if you really mean to repoint it at this home.",
            )]),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gateway_service_owner:unit_belongs_to_caller`
fn unit_belongs_to_caller(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_path = locals.take("unit_path");
        let system = locals.take("system");
        let action = locals.take("action");
        let run_as_user = locals.take("run_as_user");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let mut home = call(
            world,
            "hermes_cli.gateway_service_owner:service_home_for_unit",
            Args::new([unit_path.clone(), system.clone()]),
        )
        .await?;
        if world.is_true(&system).await? && world.is_true(&run_as_user).await? {
            let mut done_1 = block(async {
                home = call(
                    world,
                    "hermes_cli.gateway_service_owner:Path",
                    Args::new([world
                        .call(
                            &gw,
                            "_hermes_home_for_target_user",
                            Args::new([item(
                                world,
                                &world
                                    .call(
                                        &gw,
                                        "_system_service_identity",
                                        Args::new([run_as_user.clone()]),
                                    )
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?]),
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
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let belongs = call(
            world,
            "hermes_cli.gateway_service_owner:definition_belongs_to_home",
            Args::new([unit_path.clone(), home.clone(), action.clone()]),
        )
        .await?;
        if world.is_true(&belongs).await?
            && world.is_true(&system).await?
            && (equal(world, &action, &text("rewrite")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_service_owner:refuse_unknown_unit_account",
                        Args::new([unit_path.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &gw,
                    "_sync_hermes_home_from_systemd_unit",
                    Args::default().with("system", system.clone()),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        Ok(belongs.clone())
    })
}

/// `hermes_cli.gateway_service_owner:foreign_systemd_unit_home`
fn foreign_systemd_unit_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let system = locals.take("system");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let unit_home = world
            .call(
                &gw,
                "_hermes_home_pinned_by_unit",
                Args::new([world
                    .call(
                        &gw,
                        "get_systemd_unit_path",
                        Args::default().with("system", system.clone()),
                    )
                    .await?]),
            )
            .await?;
        if !world.is_true(&unit_home).await? {
            return Ok(Val::None);
        }
        let mut unit = Val::None;
        let mut mine = Val::None;
        let mut done_1 = block(async {
            unit = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.gateway_service_owner:Path",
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
                .await?;
            mine = world
                .call(
                    &world.call(&gw, "get_hermes_home", Args::default()).await?,
                    "resolve",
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
        if equal(world, &unit, &mine).await? {
            return Ok(Val::None);
        }
        let account_default_hermes_home = world
            .look_up("hermes_constants:account_default_hermes_home")
            .await?;
        if equal(
            world,
            &mine,
            &world
                .call(
                    &world
                        .call(&account_default_hermes_home, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(unit_home.clone())
    })
}

/// `hermes_cli.gateway_service_owner:service_operation`
fn service_operation(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "get",
                Args::default(),
            )
            .await?
            .is_none()
        {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let operation = call(
            world,
            "hermes_cli.gateway_service_owner:_ServiceOperation",
            Args::default().with(
                "caller_env",
                call(world, "os:environ.get", Args::new([text("HERMES_HOME")])).await?,
            ),
        )
        .await?;
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "set",
                Args::new([operation.clone()]),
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
                    &world
                        .look_up("hermes_cli.gateway_service_owner:_operation")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            if world
                .is_true(&world.get(&operation, "adopted").await?)
                .await?
            {
                if world.get(&operation, "caller_env").await?.is_none() {
                    call(
                        world,
                        "os:environ.pop",
                        Args::new([text("HERMES_HOME"), Val::None]),
                    )
                    .await?;
                } else {
                    let new_3 = world.get(&operation, "caller_env").await?;
                    put_item(
                        world,
                        &world.look_up("os:environ").await?,
                        &text("HERMES_HOME"),
                        new_3,
                    )
                    .await?;
                }
            }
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

/// `hermes_cli.gateway_service_owner:separate_service_operations`
fn separate_service_operations(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "set",
                Args::new([Val::None]),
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
                    &world
                        .look_up("hermes_cli.gateway_service_owner:_operation")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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

/// `hermes_cli.gateway_service_owner:note_adopted_system_home`
fn note_adopted_system_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_home = locals.take("unit_home");
        let operation = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if !operation.is_none() {
            world.set(&operation, "adopted", Val::Bool(true)).await?;
            call(
                world,
                "hermes_cli.gateway_service_owner:note_system_unit_home",
                Args::new([unit_home.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_owner:note_system_unit_home`
fn note_system_unit_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_home = locals.take("unit_home");
        let account_default_hermes_home = world
            .look_up("hermes_constants:account_default_hermes_home")
            .await?;
        let operation = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if operation.is_none() {
            return Ok(Val::None);
        }
        let gw = world.look_up("hermes_cli.gateway").await?;
        let prior_home = world
            .call(
                &{
                    let first_1 = world.get(&operation, "caller_env").await?;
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
        let home = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_service_owner:Path",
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
            .await?;
        let own = set(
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
        if world.is_true(&prior_home).await? {
            world
                .call(
                    &own,
                    "add",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.gateway_service_owner:Path",
                                        Args::new([prior_home.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
        }
        let mut service = Val::None;
        if !contains(world, &world.get(&operation, "unit_replies").await?, &{
            service = world.call(&gw, "get_service_name", Args::default()).await?;
            service.clone()
        })
        .await?
        {
            let new_2 = world
                .call(
                    &gw,
                    "_systemctl_show",
                    Args::new([Val::tuple([text("User"), text("DynamicUser")])])
                        .with("system", Val::Bool(true)),
                )
                .await?;
            put_item(
                world,
                &world.get(&operation, "unit_replies").await?,
                &service,
                new_2,
            )
            .await?;
        }
        let mut account = call(
            world,
            "hermes_cli.gateway_service_owner:_unit_account",
            Args::new([
                item(
                    world,
                    &world.get(&operation, "unit_replies").await?,
                    &service,
                )
                .await?,
                Val::Bool(contains(world, &own, &home).await?),
            ]),
        )
        .await?;
        let keys = Val::tuple([
            call(
                world,
                "hermes_cli.gateway_service_owner:_home_key",
                Args::new([unit_home.clone()]),
            )
            .await?,
            call(world, "builtins:str", Args::new([home.clone()])).await?,
        ]);
        let records = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &keys).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let key_2 = thing_5;
                all_3.push(
                    world
                        .call(
                            &world.get(&operation, "unit_homes").await?,
                            "get",
                            Args::new([key_2.clone()]),
                        )
                        .await?,
                );
            }
            all_3
        });
        let moved = Val::Bool({
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &records).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let record_2 = thing_9;
                if (world.is_true(&record_2).await?
                    && (!equal(
                        world,
                        &item(world, &record_2, &Val::Int(1)).await?,
                        &call(world, "builtins:str", Args::new([home.clone()])).await?,
                    )
                    .await?))
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        });
        account = {
            let first_11 = {
                let mut found_12 = None;
                let mut each_14 = Each::of(world, &records).await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let record_2 = thing_15;
                    if !(world.is_true(&record_2).await?
                        && world
                            .is_true(&item(world, &record_2, &Val::Int(0)).await?)
                            .await?)
                    {
                        continue;
                    }
                    found_12 = Some(item(world, &record_2, &Val::Int(0)).await?);
                    break 'search_13;
                }
                match found_12 {
                    Some(found_12) => found_12,
                    None => Val::None,
                }
            };
            if world.is_true(&first_11).await? {
                first_11
            } else {
                {
                    let first_10 = account.clone();
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        if world.is_true(&moved).await? {
                            world
                                .look_up("hermes_cli.gateway_service_owner:UNKNOWN_ACCOUNT")
                                .await?
                        } else {
                            Val::None
                        }
                    }
                }
            }
        };
        let mut each_16 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([keys.clone(), records.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19] = unpack(world, &thing_17).await?;
            let key = part_18;
            let record = part_19;
            let new_20 = Val::tuple([
                account.clone(),
                if world.is_true(&record).await? {
                    item(world, &record, &Val::Int(1)).await?
                } else {
                    call(world, "builtins:str", Args::new([home.clone()])).await?
                },
            ]);
            put_item(
                world,
                &world.get(&operation, "unit_homes").await?,
                &key,
                new_20,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_owner:_home_key`
fn home_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "posixpath:normpath",
            Args::new([call(
                world,
                "posixpath:expanduser",
                Args::new([call(
                    world,
                    "posixpath:expandvars",
                    Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_owner:_unit_account`
fn unit_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let shown_ = locals.take("shown");
        let own_home = locals.take("own_home");
        let pwd = world.look_up("pwd").await?;
        let user = world
            .call(&shown_, "get", Args::new([text("User")]))
            .await?;
        if user.is_none()
            || (!equal(
                world,
                &world
                    .call(&shown_, "get", Args::new([text("DynamicUser")]))
                    .await?,
                &text("no"),
            )
            .await?)
        {
            return Ok(if world.is_true(&own_home).await? {
                Val::None
            } else {
                world
                    .look_up("hermes_cli.gateway_service_owner:UNKNOWN_ACCOUNT")
                    .await?
            });
        }
        let mut uid = Val::None;
        let mut done_1 = block(async {
            uid = if world.is_true(&user).await? {
                if world
                    .is_true(&world.call(&user, "isdigit", Args::default()).await?)
                    .await?
                {
                    call(world, "builtins:int", Args::new([user.clone()])).await?
                } else {
                    world
                        .get(
                            &world
                                .call(&pwd, "getpwnam", Args::new([user.clone()]))
                                .await?,
                            "pw_uid",
                        )
                        .await?
                }
            } else {
                Val::Int(0)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(user.clone()));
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
                &uid,
                &call(world, "os:geteuid", Args::default()).await?,
            )
            .await?
            {
                Val::None
            } else {
                {
                    let first_3 = user.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("root")
                    }
                }
            },
        )
    })
}

/// `hermes_cli.gateway_service_owner:adopted_foreign_service_account`
fn adopted_foreign_service_account(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        call(
            world,
            "hermes_cli.gateway_service_owner:foreign_service_home_account",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_owner:foreign_service_home_account`
fn foreign_service_home_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        item(
            world,
            &call(
                world,
                "hermes_cli.gateway_service_owner:_home_decision",
                Args::new([home.clone()]),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_owner:_home_decision`
fn home_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let operation = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_service_owner:_operation")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if operation.is_none()
            || !(world
                .is_true(&call(world, "builtins:str", Args::new([home.clone()])).await?)
                .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let referent = call(
            world,
            "builtins:str",
            Args::new([world
                .call(
                    &call(
                        world,
                        "hermes_cli.gateway_service_owner:Path",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let record = {
            let first_1 = world
                .call(
                    &world.get(&operation, "unit_homes").await?,
                    "get",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_service_owner:_home_key",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.get(&operation, "unit_homes").await?,
                        "get",
                        Args::new([referent.clone()]),
                    )
                    .await?
            }
        };
        if record.is_none() {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        Ok(Val::tuple([Val::Bool(true), {
            let first_2 = item(world, &record, &Val::Int(0)).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                if !equal(world, &referent, &item(world, &record, &Val::Int(1)).await?).await? {
                    world
                        .look_up("hermes_cli.gateway_service_owner:UNKNOWN_ACCOUNT")
                        .await?
                } else {
                    Val::None
                }
            }
        }]))
    })
}

/// `hermes_cli.gateway_service_owner:reads_local_config_only`
fn reads_local_config_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let uid = locals.take("uid");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.gateway_service_owner:_home_decision",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let judged = part_1;
        let account = part_2;
        if !account.is_none() {
            return Ok(Val::Bool(true));
        }
        if uid.is_none()
            || (equal(
                world,
                &uid,
                &call(world, "os:geteuid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world.is_true(&judged).await?
                && (equal(
                    world,
                    &uid,
                    &call(
                        world,
                        "hermes_cli.gateway_service_owner:_installed_unit_uid",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)),
        ))
    })
}

/// `hermes_cli.gateway_service_owner:_installed_unit_uid`
fn installed_unit_uid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gw = world.look_up("hermes_cli.gateway").await?;
        let account = call(
            world,
            "hermes_cli.gateway_service_owner:installed_unit_account",
            Args::new([world
                .call(
                    &gw,
                    "get_systemd_unit_path",
                    Args::default().with("system", Val::Bool(true)),
                )
                .await?]),
        )
        .await?;
        let ids = if !account.is_none() {
            call(
                world,
                "hermes_cli.gateway_service_owner:account_ids",
                Args::new([account.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        Ok(if ids.is_none() {
            Val::None
        } else {
            item(world, &ids, &Val::Int(1)).await?
        })
    })
}

/// `hermes_cli.gateway_service_owner:watchdog_setting`
fn watchdog_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let uid = locals.take("uid");
        let load_gateway_config = locals.take("load_gateway_config");
        let read_systemd_watchdog_setting = world
            .look_up("gateway.config_loader:read_systemd_watchdog_setting")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let local_only = call(
            world,
            "hermes_cli.gateway_service_owner:reads_local_config_only",
            Args::new([home.clone(), uid.clone()]),
        )
        .await?;
        if world.is_true(&local_only).await?
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_service_owner:Path",
                            Args::new([home.clone()]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return world
                .call(
                    &read_systemd_watchdog_setting,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.gateway_service_owner:Path",
                        Args::new([home.clone()]),
                    )
                    .await?])
                    .with("local_file", local_only.clone()),
                )
                .await;
        }
        world
            .get(
                &world
                    .call(&load_gateway_config, "__call__", Args::default())
                    .await?,
                "systemd_watchdog_seconds",
            )
            .await
    })
}

/// `hermes_cli.gateway_service_owner:timeout_config`
fn timeout_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_raw_config = locals.take("read_raw_config");
        let read = world
            .look_up("hermes_cli.gateway_service_writes:timeout_config")
            .await?;
        world
            .call(&read, "__call__", Args::new([read_raw_config.clone()]))
            .await
    })
}

/// `hermes_cli.gateway_service_owner:api_server_config`
fn api_server_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_gateway_config = locals.take("load_gateway_config");
        let read = world
            .look_up("hermes_cli.gateway_service_writes:api_server_config")
            .await?;
        world
            .call(&read, "__call__", Args::new([load_gateway_config.clone()]))
            .await
    })
}

/// `hermes_cli.gateway_service_owner:refuse_foreign_systemd_unit`
fn refuse_foreign_systemd_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let system = locals.take("system");
        let gw = world.look_up("hermes_cli.gateway").await?;
        let unit_home = call(
            world,
            "hermes_cli.gateway_service_owner:foreign_systemd_unit_home",
            Args::new([system.clone()]),
        )
        .await?;
        if unit_home.is_none() {
            return Ok(Val::None);
        }
        world.call(&gw, "print_error", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Refusing to ");
shown_1 += &shown(world, &action, ' ', "").await?;
shown_1.push_str(" ");
shown_1 += &shown(world, &world.call(&gw, "get_service_name", Args::default()).await?, ' ', "").await?;
shown_1.push_str(": that ");
shown_1 += &shown(world, &world.call(&gw, "_service_scope_label", Args::new([system.clone()])).await?, ' ', "").await?;
shown_1.push_str(" unit runs HERMES_HOME=");
shown_1 += &shown(world, &unit_home, ' ', "").await?;
shown_1.push_str(", but this process has HERMES_HOME=");
shown_1 += &shown(world, &world.call(&gw, "get_hermes_home", Args::default()).await?, ' ', "").await?;
shown_1.push_str(".\nIt belongs to another Hermes install. Run this from that install's HERMES_HOME.");
Val::from(shown_1) }])).await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_owner:refuse_foreign_launchd_plist`
fn refuse_foreign_launchd_plist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let gw = world.look_up("hermes_cli.gateway").await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_service_owner:definition_belongs_to_home",
                    Args::new([
                        world
                            .call(&gw, "get_launchd_plist_path", Args::default())
                            .await?,
                        world.call(&gw, "get_hermes_home", Args::default()).await?,
                        verb.clone(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_owner:service_definition_homes`
fn service_definition_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition = locals.take("definition");
        let re = world.look_up("re").await?;
        let mut homes = world
            .call(
                &re,
                "findall",
                Args::new([text("HERMES_HOME=([^\"\\r\\n]+)"), definition.clone()]),
            )
            .await?;
        homes = change(
            world,
            Op::Add,
            &homes,
            &world
                .call(
                    &re,
                    "findall",
                    Args::new([
                        text("<key>HERMES_HOME</key>\\s*<string>(.*?)</string>"),
                        definition.clone(),
                    ])
                    .with("flags", world.get(&re, "DOTALL").await?),
                )
                .await?,
        )
        .await?;
        homes = change(
            world,
            Op::Add,
            &homes,
            &world
                .call(
                    &re,
                    "findall",
                    Args::new([
                        text("Item\\(\"HERMES_HOME\"\\)\\s*=\\s*\"([^\"\\r\\n]+)\""),
                        definition.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        Ok(homes.clone())
    })
}

/// `hermes_cli.gateway_service_owner:service_definition_launchers`
fn service_definition_launchers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition = locals.take("definition");
        let re = world.look_up("re").await?;
        let found = world
            .call(
                &re,
                "findall",
                Args::new([
                    text("\"((?:[A-Za-z]:[\\\\/]|\\\\\\\\|/)[^\"\\r\\n]*\\.(?:vbs|cmd))\""),
                    definition.clone(),
                ])
                .with("flags", world.get(&re, "IGNORECASE").await?),
            )
            .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([found.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_service_owner:temp_home_in_service_definition`
fn temp_home_in_service_definition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition = locals.take("definition");
        let tempfile = world.look_up("tempfile").await?;
        let candidates = call(
            world,
            "hermes_cli.gateway_service_owner:service_definition_homes",
            Args::new([definition.clone()]),
        )
        .await?;
        let temp_roots = set(
            world,
            vec![
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_service_owner:Path",
                            Args::new([world
                                .call(&tempfile, "gettempdir", Args::default())
                                .await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                call(
                    world,
                    "hermes_cli.gateway_service_owner:Path",
                    Args::new([text("/tmp")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_service_owner:Path",
                    Args::new([text("/var/tmp")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_service_owner:Path",
                    Args::new([text("/private/tmp")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.gateway_service_owner:Path",
                    Args::new([text("/private/var/tmp")]),
                )
                .await?,
            ],
        )
        .await?;
        let mut resolved = Val::None;
        let mut each_1 = Each::of(world, &candidates).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw = thing_2;
            let mut done_3 = block(async {
                resolved = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.gateway_service_owner:Path",
                            Args::new([world
                                .call(
                                    &world.call(&raw, "strip", Args::default()).await?,
                                    "strip",
                                    Args::new([text("\"")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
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
                        world.name("builtins:ValueError")?,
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
            if {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &temp_roots).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let root = thing_8;
                    if ((equal(world, &resolved, &root).await?)
                        || (contains(world, &world.get(&resolved, "parents").await?, &root)
                            .await?))
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            } {
                return world.call(&raw, "strip", Args::default()).await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_service_owner:refuse_service_write`
fn refuse_service_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition = locals.take("definition");
        let kind = locals.take("kind");
        let system = locals.take("system");
        let run_as_user = locals.take("run_as_user");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway_service_owner:refuse_temp_home_service_write",
                Args::new([definition.clone(), kind.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_service_owner:refuse_unbootable_launcher_write",
                    Args::new([definition.clone(), kind.clone()])
                        .with("system", system.clone())
                        .with("run_as_user", run_as_user.clone()),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.gateway_service_owner:refuse_temp_home_service_write`
fn refuse_temp_home_service_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let definition = locals.take("definition");
        let kind = locals.take("kind");
        let temp_home = call(
            world,
            "hermes_cli.gateway_service_owner:temp_home_in_service_definition",
            Args::new([definition.clone()]),
        )
        .await?;
        if temp_home.is_none() {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✗ Refusing to write the gateway ");
                shown_1 += &shown(world, &kind, ' ', "").await?;
                shown_1.push_str(": HERMES_HOME resolves to a temporary directory (");
                shown_1 += &shown(world, &temp_home, ' ', "").await?;
                shown_1.push_str(").");
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::new([text("  This usually means a test/E2E environment exported HERMES_HOME. Unset it (or run from a clean shell) and retry.")])).await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.gateway_service_owner:pinned_home", pinned_home),
    code!("hermes_cli.gateway_service_owner:_resolve", resolve),
    code!(
        "hermes_cli.gateway_service_owner:service_home_for_unit",
        service_home_for_unit
    ),
    code!(
        "hermes_cli.gateway_service_owner:definition_belongs_to_home",
        definition_belongs_to_home
    ),
    code!(
        "hermes_cli.gateway_service_owner:unit_belongs_to_caller",
        unit_belongs_to_caller
    ),
    code!(
        "hermes_cli.gateway_service_owner:foreign_systemd_unit_home",
        foreign_systemd_unit_home
    ),
    code!(
        "hermes_cli.gateway_service_owner:service_operation",
        service_operation
    ),
    code!(
        "hermes_cli.gateway_service_owner:separate_service_operations",
        separate_service_operations
    ),
    code!(
        "hermes_cli.gateway_service_owner:note_adopted_system_home",
        note_adopted_system_home
    ),
    code!(
        "hermes_cli.gateway_service_owner:note_system_unit_home",
        note_system_unit_home
    ),
    code!("hermes_cli.gateway_service_owner:_home_key", home_key),
    code!(
        "hermes_cli.gateway_service_owner:_unit_account",
        unit_account
    ),
    code!(
        "hermes_cli.gateway_service_owner:adopted_foreign_service_account",
        adopted_foreign_service_account
    ),
    code!(
        "hermes_cli.gateway_service_owner:foreign_service_home_account",
        foreign_service_home_account
    ),
    code!(
        "hermes_cli.gateway_service_owner:_home_decision",
        home_decision
    ),
    code!(
        "hermes_cli.gateway_service_owner:reads_local_config_only",
        reads_local_config_only
    ),
    code!(
        "hermes_cli.gateway_service_owner:_installed_unit_uid",
        installed_unit_uid
    ),
    code!(
        "hermes_cli.gateway_service_owner:watchdog_setting",
        watchdog_setting
    ),
    code!(
        "hermes_cli.gateway_service_owner:timeout_config",
        timeout_config
    ),
    code!(
        "hermes_cli.gateway_service_owner:api_server_config",
        api_server_config
    ),
    code!(
        "hermes_cli.gateway_service_owner:refuse_foreign_systemd_unit",
        refuse_foreign_systemd_unit
    ),
    code!(
        "hermes_cli.gateway_service_owner:refuse_foreign_launchd_plist",
        refuse_foreign_launchd_plist
    ),
    code!(
        "hermes_cli.gateway_service_owner:service_definition_homes",
        service_definition_homes
    ),
    code!(
        "hermes_cli.gateway_service_owner:service_definition_launchers",
        service_definition_launchers
    ),
    code!(
        "hermes_cli.gateway_service_owner:temp_home_in_service_definition",
        temp_home_in_service_definition
    ),
    code!(
        "hermes_cli.gateway_service_owner:refuse_service_write",
        refuse_service_write
    ),
    code!(
        "hermes_cli.gateway_service_owner:refuse_temp_home_service_write",
        refuse_temp_home_service_write
    ),
];
