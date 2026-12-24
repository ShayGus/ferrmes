//! `hermes_cli.gateway_multiplex_mode` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag`
fn explicit_multiplex_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let env_multiplex_profiles_override = world
            .look_up("gateway.config:_env_multiplex_profiles_override")
            .await?;
        let parse_bool_token = world.look_up("utils.booleans:parse_bool_token").await?;
        let env = world
            .call(
                &env_multiplex_profiles_override,
                "__call__",
                Args::default(),
            )
            .await?;
        if !env.is_none() {
            return Ok(env.clone());
        }
        let cfg_path = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gateway_multiplex_mode:Path",
                Args::new([default_home.clone()]),
            )
            .await?,
            &text("config.yaml"),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([cfg_path.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        let cfg = {
            let first_1 = world
                .call(
                    &read_user_config_raw,
                    "__call__",
                    Args::new([cfg_path.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let gateway_section = if world
            .is_instance(
                &world
                    .call(&cfg, "get", Args::new([text("gateway")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&cfg, "get", Args::new([text("gateway")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let mut value = world
            .call(&cfg, "get", Args::new([text("multiplex_profiles")]))
            .await?;
        if value.is_none() {
            value = world
                .call(
                    &gateway_section,
                    "get",
                    Args::new([text("multiplex_profiles")]),
                )
                .await?;
        }
        if value.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let parsed = world
                .call(&parse_bool_token, "__call__", Args::new([value.clone()]))
                .await?;
            return Ok(if parsed.is_none() {
                Val::Bool(true)
            } else {
                parsed.clone()
            });
        }
        call(world, "builtins:bool", Args::new([value.clone()])).await
    })
}

/// `hermes_cli.gateway_multiplex_mode:settled_explicit_flag`
fn settled_explicit_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(if world.is_true(&value).await? {
            Val::Bool(true)
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_multiplex_mode:host_serves_named_profile`
fn host_serves_named_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let home = locals.take("home");
        let profile_is_standalone = world
            .look_up("hermes_cli.profiles:profile_is_standalone")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &profile_is_standalone,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:settled_explicit_flag",
            Args::new([call(
                world,
                "hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag",
                Args::new([default_home.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_mode:default_gateway_multiplexes`
fn default_gateway_multiplexes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_home = locals.take("default_home");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let recorded_served_profiles = world
            .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
            .await?;
        let root = if !default_home.is_none() {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:Path",
                Args::new([default_home.clone()]),
            )
            .await?
        } else {
            world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?
        };
        let recorded = world
            .call(
                &recorded_served_profiles,
                "__call__",
                Args::new([root.clone()]),
            )
            .await?;
        if !recorded.is_none() {
            return call(world, "builtins:bool", Args::new([recorded.clone()])).await;
        }
        let flag = call(
            world,
            "hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag",
            Args::new([root.clone()]),
        )
        .await?;
        Ok(if flag.is_none() {
            Val::Bool(false)
        } else {
            Val::Bool(true)
        })
    })
}

/// `hermes_cli.gateway_multiplex_mode:_standalone_launcher`
fn standalone_launcher(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let profile_is_standalone = world
            .look_up("hermes_cli.profiles:profile_is_standalone")
            .await?;
        let home = world
            .call(&get_hermes_home, "__call__", Args::default())
            .await?;
        Ok({
            let first_1 = Val::Bool(
                !contains(
                    world,
                    &Val::tuple([Val::None, text("default")]),
                    &world
                        .call(
                            &profile_name_for_home,
                            "__call__",
                            Args::new([home.clone()]),
                        )
                        .await?,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &profile_is_standalone,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.gateway_multiplex_mode:standalone_launcher_decision`
fn standalone_launcher_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:_standalone_launcher",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .set(&config, "multiplex_profiles", Val::Bool(false))
            .await?;
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
            Args::new([
                Val::Bool(false),
                text("guard"),
                world
                    .look_up("hermes_cli.gateway_multiplex_mode:STANDALONE_PROFILE_REASON")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_mode:implicit_multiplex_blocker`
fn implicit_multiplex_blocker(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles_to_serve = world
            .look_up("hermes_cli.profiles:profiles_to_serve")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:_standalone_launcher",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return world
                .look_up("hermes_cli.gateway_multiplex_mode:STANDALONE_PROFILE_REASON")
                .await;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &profiles_to_serve,
                        "__call__",
                        Args::default()
                            .with("multiplex", Val::Bool(true))
                            .with("include_parked", Val::Bool(true))
                            .with("include_run_elsewhere", Val::Bool(true)),
                    )
                    .await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return world
                .look_up("hermes_cli.gateway_multiplex_mode:SINGLE_PROFILE_REASON")
                .await;
        }
        let migrate_command = world
            .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
            .await?;
        let host_supports_migration = world
            .look_up("hermes_cli.gateway_migrate:_host_supports_migration")
            .await?;
        let build_migration_plan = world
            .look_up("hermes_cli.gateway_migrate:build_migration_plan")
            .await?;
        let host_reason = world
            .call(&host_supports_migration, "__call__", Args::default())
            .await?;
        if world.is_true(&host_reason).await? {
            return Ok(host_reason.clone());
        }
        let plan = world
            .call(&build_migration_plan, "__call__", Args::default())
            .await?;
        if world
            .is_true(&world.get(&plan, "standalone_secondaries").await?)
            .await?
        {
            let owned = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 =
                            Each::of(world, &world.get(&plan, "standalone_secondaries").await?)
                                .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let p = thing_3;
                            all_1.push({
                                let mut shown_4 = String::new();
                                shown_4.push_str("'");
                                shown_4 +=
                                    &shown(world, &world.get(&p, "name").await?, ' ', "").await?;
                                shown_4.push_str("' (");
                                shown_4 += &shown(
                                    world,
                                    &if world.is_true(&world.get(&p, "pid").await?).await? {
                                        op(
                                            world,
                                            Op::Add,
                                            &text("pid "),
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([world.get(&p, "pid").await?]),
                                            )
                                            .await?,
                                        )
                                        .await?
                                    } else {
                                        world.call(&p, "service_label", Args::default()).await?
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str(")");
                                Val::from(shown_4)
                            });
                        }
                        all_1
                    })]),
                )
                .await?;
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("profile(s) ");
                shown_5 += &shown(world, &owned, ' ', "").await?;
                shown_5.push_str(" still run their own gateway; fold them with `");
                shown_5 += &shown(world, &migrate_command, ' ', "").await?;
                shown_5.push_str("`");
                Val::from(shown_5)
            });
        }
        if world.is_true(&world.get(&plan, "blocked").await?).await? {
            return world
                .call(
                    &text("; "),
                    "join",
                    Args::new([world.get(&plan, "blockers").await?]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_multiplex_mode:_default_profile_home`
fn default_profile_home(locals: Locals) -> BoxFuture<'static, Result> {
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

/// `hermes_cli.gateway_multiplex_mode:persist_resolved_default`
fn persist_resolved_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decision = locals.take("decision");
        let mut default_home = locals.take("default_home");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        if !(world
            .is_true(&world.get(&decision, "enabled").await?)
            .await?)
            || (equal(
                world,
                &world.get(&decision, "source").await?,
                &text("guard"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        default_home = if !default_home.is_none() {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:Path",
                Args::new([default_home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:_default_profile_home",
                Args::default(),
            )
            .await?
        };
        let cfg_path = op(world, Op::Div, &default_home, &text("config.yaml")).await?;
        let mut in_file = Val::None;
        let mut done_1 = block(async {
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let cfg = if world
                .is_true(
                    &world
                        .call(&config_exists, "__call__", Args::new([cfg_path.clone()]))
                        .await?,
                )
                .await?
            {
                {
                    let first_2 = world
                        .call(
                            &read_user_config_raw,
                            "__call__",
                            Args::new([cfg_path.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                }
            } else {
                NewDict::default().done()
            };
            let section = if world
                .is_instance(
                    &world
                        .call(&cfg, "get", Args::new([text("gateway")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                world
                    .call(&cfg, "get", Args::new([text("gateway")]))
                    .await?
            } else {
                NewDict::default().done()
            };
            in_file = world
                .call(
                    &cfg,
                    "get",
                    Args::new([
                        text("multiplex_profiles"),
                        world
                            .call(&section, "get", Args::new([text("multiplex_profiles")]))
                            .await?,
                    ]),
                )
                .await?;
            if matches!(in_file.clone(), Val::Bool(true)) {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let write_multiplex_flag = world
                .look_up("hermes_cli.gateway_migrate:_write_multiplex_flag")
                .await?;
            world
                .call(
                    &write_multiplex_flag,
                    "__call__",
                    Args::new([default_home.clone(), Val::Bool(true)]),
                )
                .await?;
            if equal(
                world,
                &world.get(&decision, "source").await?,
                &text("retired-opt-out"),
            )
            .await?
            {
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &default_home,
                            &world
                                .look_up("hermes_cli.gateway_multiplex_mode:REWRITTEN_MARKER_NAME")
                                .await?,
                        )
                        .await?,
                        "write_text",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world
                                .look_up("hermes_cli.gateway_multiplex_mode:RETIRED_OPT_OUT_REASON")
                                .await?,
                            &text("\n"),
                        )
                        .await?])
                        .with("encoding", text("utf-8")),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_multiplex_mode:logger")
                                .await?,
                            "debug",
                            Args::new([text("could not persist gateway.multiplex_profiles: true")])
                                .with("exc_info", error_3.clone()),
                        )
                        .await?;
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
        world
            .call(
                &world
                    .look_up("hermes_cli.gateway_multiplex_mode:logger")
                    .await?,
                "info",
                Args::new([
                    text("Wrote gateway.multiplex_profiles: true to %s (was %s)."),
                    cfg_path.clone(),
                    if in_file.is_none() {
                        text("unset")
                    } else {
                        call(world, "builtins:repr", Args::new([in_file.clone()])).await?
                    },
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.gateway_multiplex_mode:retired_opt_out_notice_lines`
fn retired_opt_out_notice_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:_box",
            Args::new([list(vec![
                text("⚠ gateway.multiplex_profiles: false is retired and was rewritten to true;"),
                text("one gateway per host serves every profile."),
                text(
                    "A per-profile gateway is `gateway.standalone: true` in that profile's config",
                ),
                text("(temporary shim) or `--force`."),
            ])]),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_mode:consume_rewritten_notice`
fn consume_rewritten_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut default_home = locals.take("default_home");
        default_home = if !default_home.is_none() {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:Path",
                Args::new([default_home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:_default_profile_home",
                Args::default(),
            )
            .await?
        };
        let marker = op(
            world,
            Op::Div,
            &default_home,
            &world
                .look_up("hermes_cli.gateway_multiplex_mode:REWRITTEN_MARKER_NAME")
                .await?,
        )
        .await?;
        if !(world
            .is_true(&world.call(&marker, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut done_1 = block(async {
            world.call(&marker, "unlink", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:retired_opt_out_notice_lines",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_mode:_box`
fn box_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let width = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:max",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &body).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let line = thing_3;
                        all_1.push(call(world, "builtins:len", Args::new([line.clone()])).await?);
                    }
                    all_1
                })]),
            )
            .await?,
            &Val::Int(2),
        )
        .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            all_4.push(
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("┌"),
                        &op(world, Op::Mul, &text("─"), &width).await?,
                    )
                    .await?,
                    &text("┐"),
                )
                .await?,
            );
            all_4.extend(
                world
                    .items(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &body).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let line = thing_7;
                            all_5.push({
                                let mut shown_8 = String::new();
                                shown_8.push_str("│ ");
                                shown_8 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &line,
                                            "ljust",
                                            Args::new([
                                                op(world, Op::Sub, &width, &Val::Int(1)).await?
                                            ]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str("│");
                                Val::from(shown_8)
                            });
                        }
                        all_5
                    }))
                    .await?,
            );
            all_4.push(
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("└"),
                        &op(world, Op::Mul, &text("─"), &width).await?,
                    )
                    .await?,
                    &text("┘"),
                )
                .await?,
            );
            all_4
        }))
    })
}

/// `hermes_cli.gateway_multiplex_mode:resolve_multiplex_mode`
fn resolve_multiplex_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let current = call(
            world,
            "builtins:getattr",
            Args::new([config.clone(), text("multiplex_profiles"), Val::None]),
        )
        .await?;
        let standalone = call(
            world,
            "hermes_cli.gateway_multiplex_mode:standalone_launcher_decision",
            Args::new([config.clone()]),
        )
        .await?;
        if !standalone.is_none() {
            return Ok(standalone.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:settled_explicit_flag",
                    Args::new([current.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
                Args::new([Val::Bool(true), text("config")]),
            )
            .await;
        }
        let retired_opt_out = Val::Bool(matches!(current.clone(), Val::Bool(false)));
        let mut blocker = Val::None;
        let mut done_1 = block(async {
            blocker = call(
                world,
                "hermes_cli.gateway_multiplex_mode:implicit_multiplex_blocker",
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
                                .look_up("hermes_cli.gateway_multiplex_mode:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Multiplex preflight failed; starting standalone: %s"),
                                exc.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    blocker = {
                        let mut shown_3 = String::new();
                        shown_3.push_str("preflight failed (");
                        shown_3 += &shown(world, &exc, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    };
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
        let mut decision = Val::None;
        if world.is_true(&blocker).await? {
            decision = call(
                world,
                "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
                Args::new([Val::Bool(false), text("guard"), blocker.clone()]),
            )
            .await?;
        } else if world.is_true(&retired_opt_out).await? {
            decision = call(
                world,
                "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
                Args::new([
                    Val::Bool(true),
                    text("retired-opt-out"),
                    world
                        .look_up("hermes_cli.gateway_multiplex_mode:RETIRED_OPT_OUT_REASON")
                        .await?,
                ]),
            )
            .await?;
        } else {
            decision = call(
                world,
                "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
                Args::new([
                    Val::Bool(true),
                    text("default"),
                    text("gateway.multiplex_profiles unset; default applies"),
                ]),
            )
            .await?;
        }
        world
            .set(
                &config,
                "multiplex_profiles",
                world.get(&decision, "enabled").await?,
            )
            .await?;
        Ok(decision.clone())
    })
}

/// `hermes_cli.gateway_multiplex_mode:record_multiplex_decision`
fn record_multiplex_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decision = locals.take("decision");
        let mut done_1 = block(async {
            let owns_gateway_runtime_lock = world
                .look_up("gateway.status:owns_gateway_runtime_lock")
                .await?;
            let write_runtime_status = world.look_up("gateway.status:write_runtime_status").await?;
            if !(world
                .is_true(
                    &world
                        .call(&owns_gateway_runtime_lock, "__call__", Args::default())
                        .await?,
                )
                .await?)
            {
                let new_2 = list(vec![decision.clone()]);
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_multiplex_mode:_pending_decision")
                        .await?,
                    &slice(world, Val::None, Val::None, Val::None).await?,
                    new_2,
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_multiplex_mode:_pending_decision")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &write_runtime_status,
                    "__call__",
                    Args::default().with(
                        "multiplex_standalone_reason",
                        if equal(
                            world,
                            &world.get(&decision, "source").await?,
                            &text("guard"),
                        )
                        .await?
                        {
                            world.get(&decision, "reason").await?
                        } else {
                            Val::None
                        },
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.gateway_multiplex_mode:logger")
                                .await?,
                            "debug",
                            Args::new([text("could not record the multiplex decision")])
                                .with("exc_info", error_3.clone()),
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

/// `hermes_cli.gateway_multiplex_mode:publish_pending_multiplex_decision`
fn publish_pending_multiplex_decision(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .look_up("hermes_cli.gateway_multiplex_mode:_pending_decision")
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:record_multiplex_decision",
                Args::new([item(
                    world,
                    &world
                        .look_up("hermes_cli.gateway_multiplex_mode:_pending_decision")
                        .await?,
                    &Val::Int(-1),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_multiplex_mode:log_multiplex_decision`
fn log_multiplex_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decision = locals.take("decision");
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:record_multiplex_decision",
            Args::new([decision.clone()]),
        )
        .await?;
        if equal(
            world,
            &world.get(&decision, "source").await?,
            &text("retired-opt-out"),
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_multiplex_mode:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("%s"),
                        world
                            .look_up("hermes_cli.gateway_multiplex_mode:RETIRED_OPT_OUT_REASON")
                            .await?,
                    ]),
                )
                .await?;
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:persist_resolved_default",
                Args::new([decision.clone()]),
            )
            .await?;
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:retired_opt_out_notice_lines",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let line = thing_2;
                call(world, "builtins:print", Args::new([line.clone()])).await?;
            }
        } else if (equal(
            world,
            &world.get(&decision, "source").await?,
            &text("guard"),
        )
        .await?)
            && (equal(
                world,
                &world.get(&decision, "reason").await?,
                &world
                    .look_up("hermes_cli.gateway_multiplex_mode:SINGLE_PROFILE_REASON")
                    .await?,
            )
            .await?)
        {
            world.call(&world.look_up("hermes_cli.gateway_multiplex_mode:logger").await?, "info", Args::new([text("Single-profile install: gateway.multiplex_profiles unset, serving the default profile only.")])).await?;
        } else if equal(
            world,
            &world.get(&decision, "source").await?,
            &text("guard"),
        )
        .await?
        {
            world.call(&world.look_up("hermes_cli.gateway_multiplex_mode:logger").await?, "warning", Args::new([text("This gateway stays standalone: %s. It serves only the launching profile."), world.get(&decision, "reason").await?])).await?;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:standalone_warning_lines",
                    Args::new([decision.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let line = thing_4;
                call(world, "builtins:print", Args::new([line.clone()])).await?;
            }
        } else if equal(
            world,
            &world.get(&decision, "source").await?,
            &text("default"),
        )
        .await?
        {
            world.call(&world.look_up("hermes_cli.gateway_multiplex_mode:logger").await?, "info", Args::new([text("Serving every profile on this host (gateway.multiplex_profiles unset; default on).")])).await?;
            call(
                world,
                "hermes_cli.gateway_multiplex_mode:persist_resolved_default",
                Args::new([decision.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_multiplex_mode:unserved_profiles`
fn unserved_profiles(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let profiles_to_serve = world
            .look_up("hermes_cli.profiles:profiles_to_serve")
            .await?;
        let me = {
            let first_1 = world
                .call(
                    &profile_name_for_home,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("default")
            }
        };
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &profiles_to_serve,
                        "__call__",
                        Args::default()
                            .with("multiplex", Val::Bool(true))
                            .with("include_parked", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let name = part_5;
                let _home = part_6;
                if !(!equal(world, &name, &me).await?) {
                    continue;
                }
                all_2.push(name.clone());
            }
            all_2
        }))
    })
}

/// `hermes_cli.gateway_multiplex_mode:standalone_warning_lines`
fn standalone_warning_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decision = locals.take("decision");
        let mut unserved = locals.take("unserved");
        if (!equal(
            world,
            &world.get(&decision, "source").await?,
            &text("guard"),
        )
        .await?)
            || (equal(
                world,
                &world.get(&decision, "reason").await?,
                &world
                    .look_up("hermes_cli.gateway_multiplex_mode:SINGLE_PROFILE_REASON")
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        if unserved.is_none() {
            let mut done_1 = block(async {
                unserved = call(
                    world,
                    "hermes_cli.gateway_multiplex_mode:unserved_profiles",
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
                        unserved = list(vec![]);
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
        if !world.is_true(&unserved).await? {
            return Ok(list(vec![]));
        }
        let migrate_command = world
            .look_up("hermes_cli.gateway_migrate:MIGRATE_COMMAND")
            .await?;
        let body = list(vec![
            text("⚠ This gateway is STANDALONE: it serves only its own profile."),
            op(
                world,
                Op::Add,
                &text("Profiles NOT served (their bots stay silent): "),
                &world
                    .call(&text(", "), "join", Args::new([unserved.clone()]))
                    .await?,
            )
            .await?,
            {
                let mut shown_3 = String::new();
                shown_3.push_str("Why: ");
                shown_3 += &shown(world, &world.get(&decision, "reason").await?, ' ', "").await?;
                Val::from(shown_3)
            },
            {
                let mut shown_4 = String::new();
                shown_4.push_str("Fix: ");
                shown_4 += &shown(world, &migrate_command, ' ', "").await?;
                Val::from(shown_4)
            },
        ]);
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:_box",
            Args::new([body.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_multiplex_mode:recorded_standalone_reason`
fn recorded_standalone_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state_path = locals.take("state_path");
        let mut reason = Val::None;
        let mut done_1 = block(async {
            let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            let runtime_status_pid_is_live = world
                .look_up("gateway.status:runtime_status_pid_is_live")
                .await?;
            let record = {
                let first_2 = world
                    .call(
                        &read_runtime_status,
                        "__call__",
                        Args::new([state_path.clone()]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            if contains(
                world,
                &Val::tuple([Val::None, text("stopped"), text("startup_failed")]),
                &world
                    .call(&record, "get", Args::new([text("gateway_state")]))
                    .await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &runtime_status_pid_is_live,
                            "__call__",
                            Args::new([record.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            reason = world
                .call(
                    &record,
                    "get",
                    Args::new([text("multiplex_standalone_reason")]),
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OverflowError")?,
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
                .is_instance(&reason, &world.name("builtins:str")?)
                .await?
                && world.is_true(&reason).await?
            {
                call(world, "builtins:str", Args::new([reason.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.gateway_multiplex_mode:recorded_standalone_warning_lines`
fn recorded_standalone_warning_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = call(
            world,
            "hermes_cli.gateway_multiplex_mode:recorded_standalone_reason",
            Args::default(),
        )
        .await?;
        if !world.is_true(&reason).await? {
            return Ok(list(vec![]));
        }
        call(
            world,
            "hermes_cli.gateway_multiplex_mode:standalone_warning_lines",
            Args::new([call(
                world,
                "hermes_cli.gateway_multiplex_mode:MultiplexDecision",
                Args::new([Val::Bool(false), text("guard"), reason.clone()]),
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_multiplex_mode:explicit_multiplex_flag",
        explicit_multiplex_flag
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:settled_explicit_flag",
        settled_explicit_flag
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:host_serves_named_profile",
        host_serves_named_profile
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:default_gateway_multiplexes",
        default_gateway_multiplexes
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:_standalone_launcher",
        standalone_launcher
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:standalone_launcher_decision",
        standalone_launcher_decision
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:implicit_multiplex_blocker",
        implicit_multiplex_blocker
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:_default_profile_home",
        default_profile_home
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:persist_resolved_default",
        persist_resolved_default
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:retired_opt_out_notice_lines",
        retired_opt_out_notice_lines
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:consume_rewritten_notice",
        consume_rewritten_notice
    ),
    code!("hermes_cli.gateway_multiplex_mode:_box", box_),
    code!(
        "hermes_cli.gateway_multiplex_mode:resolve_multiplex_mode",
        resolve_multiplex_mode
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:record_multiplex_decision",
        record_multiplex_decision
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:publish_pending_multiplex_decision",
        publish_pending_multiplex_decision
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:log_multiplex_decision",
        log_multiplex_decision
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:unserved_profiles",
        unserved_profiles
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:standalone_warning_lines",
        standalone_warning_lines
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:recorded_standalone_reason",
        recorded_standalone_reason
    ),
    code!(
        "hermes_cli.gateway_multiplex_mode:recorded_standalone_warning_lines",
        recorded_standalone_warning_lines
    ),
];
