//! `hermes_cli.cli_config_load` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cli_config_load:_cli`
fn cli(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = world.look_up("cli").await?;
        Ok(cli.clone())
    })
}

/// `hermes_cli.cli_config_load:_load_prefill_messages`
fn load_prefill_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let file_path = locals.take("file_path");
        let base_dir = locals.take("base_dir");
        if !world.is_true(&file_path).await? {
            return Ok(list(vec![]));
        }
        let mut path = world
            .call(
                &call(
                    world,
                    "hermes_cli.cli_config_load:Path",
                    Args::new([file_path.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(&world.call(&path, "is_absolute", Args::default()).await?)
            .await?)
        {
            path = op(
                world,
                Op::Div,
                &{
                    let first_1 = base_dir.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .get(
                                &call(world, "hermes_cli.cli_config_load:_cli", Args::default())
                                    .await?,
                                "_hermes_home",
                            )
                            .await?
                    }
                },
                &path,
            )
            .await?;
        }
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.cli_config_load:logger").await?,
                    "warning",
                    Args::new([text("Prefill messages file not found: %s"), path.clone()]),
                )
                .await?;
            return Ok(list(vec![]));
        }
        let mut done_2 = block(async {
            let mut data = Val::None;
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                data = call(world, "json:load", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !(world
                .is_instance(&data, &world.name("builtins:list")?)
                .await?)
            {
                world
                    .call(
                        &world.look_up("hermes_cli.cli_config_load:logger").await?,
                        "warning",
                        Args::new([
                            text("Prefill messages file must contain a JSON array: %s"),
                            path.clone(),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(list(vec![])));
            }
            return Ok(Flow::Return(data.clone()));
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_6.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.cli_config_load:logger").await?,
                            "warning",
                            Args::new([
                                text("Failed to load prefill messages from %s: %s"),
                                path.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_config_load:_resolve_prefill_messages_file`
fn resolve_prefill_messages_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let session_env = world
            .look_up("agent.session_client_env:session_env")
            .await?;
        let agent_cfg = world
            .call(
                &config,
                "get",
                Args::new([text("agent"), NewDict::default().done()]),
            )
            .await?;
        Ok({
            let first_4 = world
                .call(
                    &world
                        .call(
                            &session_env,
                            "__call__",
                            Args::new([text("HERMES_PREFILL_MESSAGES_FILE")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_2 = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = world
                                        .call(
                                            &config,
                                            "get",
                                            Args::new([text("prefill_messages_file"), text("")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        if world
                            .is_instance(&agent_cfg, &world.name("builtins:dict")?)
                            .await?
                        {
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_1 = world
                                                .call(
                                                    &agent_cfg,
                                                    "get",
                                                    Args::new([
                                                        text("prefill_messages_file"),
                                                        text(""),
                                                    ]),
                                                )
                                                .await?;
                                            if world.is_true(&first_1).await? {
                                                first_1
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?
                        } else {
                            text("")
                        }
                    }
                }
            }
        })
    })
}

/// `hermes_cli.cli_config_load:_parse_reasoning_config`
fn parse_reasoning_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effort = locals.take("effort");
        let parse_reasoning_effort = world
            .look_up("hermes_constants:parse_reasoning_effort")
            .await?;
        let result = world
            .call(
                &parse_reasoning_effort,
                "__call__",
                Args::new([effort.clone()]),
            )
            .await?;
        if world.is_true(&effort).await?
            && world
                .is_true(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([effort.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            && result.is_none()
        {
            world
                .call(
                    &world.look_up("hermes_cli.cli_config_load:logger").await?,
                    "warning",
                    Args::new([
                        text("Unknown reasoning_effort '%s', using default (medium)"),
                        effort.clone(),
                    ]),
                )
                .await?;
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.cli_config_load:_parse_service_tier_config`
fn parse_service_tier_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let normal_tier_words = world.look_up("agent.fast_mode:NORMAL_TIER_WORDS").await?;
        let parse_service_tier = world.look_up("agent.fast_mode:parse_service_tier").await?;
        let tier = world
            .call(&parse_service_tier, "__call__", Args::new([raw.clone()]))
            .await?;
        if tier.is_none()
            && (!contains(
                world,
                &normal_tier_words,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = raw.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.cli_config_load:logger").await?,
                    "warning",
                    Args::new([text("Unknown service_tier '%s', ignoring"), raw.clone()]),
                )
                .await?;
        }
        Ok(tier.clone())
    })
}

/// `hermes_cli.cli_config_load:_mirror_config_to_env`
fn mirror_config_to_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let user = locals.take("user");
        let file_has_terminal_config = locals.take("file_has_terminal_config");
        let terminal_cwd_placeholders = world
            .look_up("hermes_cli.terminal_env:TERMINAL_CWD_PLACEHOLDERS")
            .await?;
        let apply_legacy_sudo_password = world
            .look_up("hermes_cli.terminal_env:apply_legacy_sudo_password")
            .await?;
        let apply_terminal_env = world
            .look_up("hermes_cli.terminal_env:apply_terminal_env")
            .await?;
        let terminal = item(world, &config, &text("terminal")).await?;
        let user_terminal = if world
            .is_instance(
                &world
                    .call(&user, "get", Args::new([text("terminal")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&user, "get", Args::new([text("terminal")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let bridged_defaults = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.cli_config_load:_TERMINAL_DEFAULTS_BRIDGED")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                if !(contains(world, &terminal, &k).await?) {
                    continue;
                }
                new_1.put(k.clone(), item(world, &terminal, &k).await?);
            }
            new_1.done()
        };
        put_item(world, &bridged_defaults, &text("backend"), text("local")).await?;
        let is_gateway = Val::Bool(
            contains(
                world,
                &world.look_up("sys:modules").await?,
                &text("gateway.run"),
            )
            .await?,
        );
        let mut raw_for_bridge = Val::None;
        if world.is_true(&is_gateway).await? {
            raw_for_bridge = {
                let new_4 = NewDict::default();
                let mut each_5 = Each::of(
                    world,
                    &world.call(&user_terminal, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let k = part_7;
                    let v = part_8;
                    if !(!equal(world, &k, &text("cwd")).await?) {
                        continue;
                    }
                    new_4.put(k.clone(), v.clone());
                }
                new_4.done()
            };
            world
                .call(
                    &bridged_defaults,
                    "pop",
                    Args::new([text("cwd"), Val::None]),
                )
                .await?;
        } else {
            raw_for_bridge = user_terminal.clone();
        }
        let resolved = world
            .call(
                &apply_terminal_env,
                "__call__",
                Args::default()
                    .with("target", world.look_up("os:environ").await?)
                    .with("raw_terminal", raw_for_bridge.clone())
                    .with("default_terminal", bridged_defaults.clone())
                    .with("should_override", file_has_terminal_config.clone()),
            )
            .await?;
        world
            .call(
                &apply_legacy_sudo_password,
                "__call__",
                Args::new([user_terminal.clone(), world.look_up("os:environ").await?]),
            )
            .await?;
        let resolved_backend = {
            let first_9 = world.get(&resolved, "backend").await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                text("local")
            }
        };
        let value_10 = resolved_backend.clone();
        put_item(world, &terminal, &text("env_type"), value_10.clone()).await?;
        put_item(world, &terminal, &text("backend"), value_10.clone()).await?;
        if !world.is_true(&is_gateway).await? {
            if equal(world, &resolved_backend, &text("local")).await? {
                let value_11 = call(world, "os:getcwd", Args::default()).await?;
                put_item(world, &terminal, &text("cwd"), value_11.clone()).await?;
                let new_12 = value_11.clone();
                put_item(
                    world,
                    &world.look_up("os:environ").await?,
                    &text("TERMINAL_CWD"),
                    new_12,
                )
                .await?;
            } else if contains(
                world,
                &terminal_cwd_placeholders,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&terminal, "get", Args::new([text("cwd"), text("")]))
                                .await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                world
                    .call(&terminal, "pop", Args::new([text("cwd"), Val::None]))
                    .await?;
            }
        }
        let browser_config = world
            .call(
                &config,
                "get",
                Args::new([text("browser"), NewDict::default().done()]),
            )
            .await?;
        if contains(world, &browser_config, &text("inactivity_timeout")).await? {
            let new_13 = call(
                world,
                "builtins:str",
                Args::new([item(world, &browser_config, &text("inactivity_timeout")).await?]),
            )
            .await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("BROWSER_INACTIVITY_TIMEOUT"),
                new_13,
            )
            .await?;
        }
        let auxiliary_config = world
            .call(
                &config,
                "get",
                Args::new([text("auxiliary"), NewDict::default().done()]),
            )
            .await?;
        let mut field = Val::None;
        let mut env_var = Val::None;
        let mut val = Val::None;
        let mut each_14 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.cli_config_load:_AUXILIARY_TASK_ENV")
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let [part_16, part_17] = unpack(world, &thing_15).await?;
            let task_key = part_16;
            let env_map = part_17;
            let task_cfg = world
                .call(
                    &auxiliary_config,
                    "get",
                    Args::new([task_key.clone(), NewDict::default().done()]),
                )
                .await?;
            if !(world
                .is_instance(&task_cfg, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let mut each_18 = Each::of(
                world,
                &world.call(&env_map, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_19) = each_18.next(world).await? {
                let [part_20, part_21] = unpack(world, &thing_19).await?;
                field = part_20;
                env_var = part_21;
                val = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&task_cfg, "get", Args::new([field.clone(), text("")]))
                                .await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&val).await?
                    && !((equal(world, &field, &text("provider")).await?)
                        && (equal(world, &val, &text("auto")).await?))
                {
                    let new_22 = val.clone();
                    put_item(world, &world.look_up("os:environ").await?, &env_var, new_22).await?;
                }
            }
        }
        let cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
        let redact = world
            .call(
                &cfg_get,
                "__call__",
                Args::new([user.clone(), text("security"), text("redact_secrets")]),
            )
            .await?;
        if !redact.is_none() {
            let new_23 = world
                .call(
                    &call(world, "builtins:str", Args::new([redact.clone()])).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("HERMES_REDACT_SECRETS"),
                new_23,
            )
            .await?;
        }
        let slow_ms = world
            .call(
                &cfg_get,
                "__call__",
                Args::new([user.clone(), text("sessions"), text("search_slow_ms")]).with(
                    "default",
                    world.look_up("hermes_cli.cli_config_load:_UNSET").await?,
                ),
            )
            .await?;
        if !is_same(
            &slow_ms,
            &world.look_up("hermes_cli.cli_config_load:_UNSET").await?,
        ) {
            let new_24 = call(world, "builtins:str", Args::new([slow_ms.clone()])).await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("HERMES_SEARCH_SLOW_MS"),
                new_24,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_config_load:_apply_cli_defaults`
fn apply_cli_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let user = locals.take("user");
        let cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
        let mut model = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        model = if world
            .is_instance(&model, &world.name("builtins:str")?)
            .await?
        {
            {
                let new_1 = NewDict::default();
                new_1.put(text("default"), model.clone());
                new_1.done()
            }
        } else {
            if world
                .is_instance(&model, &world.name("builtins:dict")?)
                .await?
            {
                model.clone()
            } else {
                NewDict::default().done()
            }
        };
        put_item(world, &config, &text("model"), {
            let new_2 = NewDict::default();
            new_2.put(text("default"), text(""));
            new_2.put(text("base_url"), text(""));
            new_2.all(&model, world).await?;
            new_2.done()
        })
        .await?;
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli.cli_config_load:_CLI_DEFAULTS")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let [part_7, part_8] = unpack(world, &part_5).await?;
            let section = part_7;
            let key = part_8;
            let value = part_6;
            if world
                .is_instance(
                    &world
                        .call(&config, "get", Args::new([section.clone()]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
                && (is_same(
                    &world
                        .call(
                            &cfg_get,
                            "__call__",
                            Args::new([user.clone(), section.clone(), key.clone()]).with(
                                "default",
                                world.look_up("hermes_cli.cli_config_load:_UNSET").await?,
                            ),
                        )
                        .await?,
                    &world.look_up("hermes_cli.cli_config_load:_UNSET").await?,
                ))
            {
                let new_9 = value.clone();
                put_item(world, &item(world, &config, &section).await?, &key, new_9).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_config_load:load_cli_config`
fn load_cli_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mapping = world.look_up("collections.abc:Mapping").await?;
        let configlayer = world.look_up("hermes_cli.config_store:ConfigLayer").await?;
        let configstore = world.look_up("hermes_cli.config_store:ConfigStore").await?;
        let store = world.call(&configstore, "active", Args::default()).await?;
        let config = world
            .call(
                &store,
                "read",
                Args::new([world.get(&configlayer, "MERGED").await?]),
            )
            .await?;
        let user = world
            .call(
                &store,
                "read",
                Args::new([world.get(&configlayer, "EFFECTIVE").await?]),
            )
            .await?;
        call(
            world,
            "hermes_cli.cli_config_load:_apply_cli_defaults",
            Args::new([config.clone(), user.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.cli_config_load:_mirror_config_to_env",
            Args::new([
                config.clone(),
                user.clone(),
                Val::Bool(
                    world
                        .is_instance(
                            &world
                                .call(&user, "get", Args::new([text("terminal")]))
                                .await?,
                            &mapping,
                        )
                        .await?,
                ),
            ]),
        )
        .await?;
        Ok(config.clone())
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config`
fn init_logging_and_display_from_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let im = Shared::of(world.look_up("importlib:import_module").await?);
        let display = Shared::of(world.closure(
            "hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>._display",
            &[],
            init_logging_and_display_from_config_display,
            vec![
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "default",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        ));
        let mut each_1 = Each::of(world, &Val::tuple([world.closure("hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>", &[], init_logging_and_display_from_config_lambda, vec![], &[("_im", &im)]), world.closure("hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>", &[], init_logging_and_display_from_config_lambda_2, vec![], &[("_im", &im)]), world.closure("hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>", &[], init_logging_and_display_from_config_lambda_3, vec![], &[("_im", &im)]), world.closure("hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>", &[], init_logging_and_display_from_config_lambda_4, vec![], &[("_display", &display), ("_im", &im)]), world.closure("hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>", &[], init_logging_and_display_from_config_lambda_5, vec![], &[("_display", &display), ("_im", &im)])])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let step = thing_2;
            let mut done_3 = block(async {
                world.call(&step, "__call__", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>._display`
fn init_logging_and_display_from_config_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let default = locals.take("default");
        world
            .call(
                &world
                    .call(
                        &world
                            .get(
                                &call(world, "hermes_cli.cli_config_load:_cli", Args::default())
                                    .await?,
                                "CLI_CONFIG",
                            )
                            .await?,
                        "get",
                        Args::new([text("display"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([key.clone(), default.clone()]),
            )
            .await
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>`
fn init_logging_and_display_from_config_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let im = locals.shared("_im");
        Ok(world
            .call(
                &world
                    .call(&im.get(), "__call__", Args::new([text("hermes_logging")]))
                    .await?,
                "setup_logging",
                Args::default().with("mode", text("cli")),
            )
            .await?)
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>`
fn init_logging_and_display_from_config_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let im = locals.shared("_im");
        Ok(world
            .call(
                &world
                    .call(
                        &im.get(),
                        "__call__",
                        Args::new([text("hermes_cli.config")]),
                    )
                    .await?,
                "print_config_warnings",
                Args::default(),
            )
            .await?)
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>`
fn init_logging_and_display_from_config_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let im = locals.shared("_im");
        Ok(world
            .call(
                &world
                    .call(
                        &im.get(),
                        "__call__",
                        Args::new([text("hermes_cli.skin_engine")]),
                    )
                    .await?,
                "init_skin_from_config",
                Args::new([world
                    .get(
                        &call(world, "hermes_cli.cli_config_load:_cli", Args::default()).await?,
                        "CLI_CONFIG",
                    )
                    .await?]),
            )
            .await?)
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>`
fn init_logging_and_display_from_config_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display = locals.shared("_display");
        let im = locals.shared("_im");
        Ok(world
            .call(
                &world
                    .call(&im.get(), "__call__", Args::new([text("agent.display")]))
                    .await?,
                "set_tool_preview_max_len",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_1 = world
                            .call(
                                &display.get(),
                                "__call__",
                                Args::new([text("tool_preview_length"), Val::Int(0)]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?]),
            )
            .await?)
    })
}

/// `hermes_cli.cli_config_load:_init_logging_and_display_from_config.<locals>.<lambda>`
fn init_logging_and_display_from_config_lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display = locals.shared("_display");
        let im = locals.shared("_im");
        Ok(world
            .call(
                &world
                    .call(&im.get(), "__call__", Args::new([text("agent.display")]))
                    .await?,
                "set_friendly_tool_labels",
                Args::new([call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &display.get(),
                            "__call__",
                            Args::new([text("friendly_tool_labels"), Val::Bool(true)]),
                        )
                        .await?]),
                )
                .await?]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cli_config_load:_cli", cli),
    code!(
        "hermes_cli.cli_config_load:_load_prefill_messages",
        load_prefill_messages
    ),
    code!(
        "hermes_cli.cli_config_load:_resolve_prefill_messages_file",
        resolve_prefill_messages_file
    ),
    code!(
        "hermes_cli.cli_config_load:_parse_reasoning_config",
        parse_reasoning_config
    ),
    code!(
        "hermes_cli.cli_config_load:_parse_service_tier_config",
        parse_service_tier_config
    ),
    code!(
        "hermes_cli.cli_config_load:_mirror_config_to_env",
        mirror_config_to_env
    ),
    code!(
        "hermes_cli.cli_config_load:_apply_cli_defaults",
        apply_cli_defaults
    ),
    code!(
        "hermes_cli.cli_config_load:load_cli_config",
        load_cli_config
    ),
    code!(
        "hermes_cli.cli_config_load:_init_logging_and_display_from_config",
        init_logging_and_display_from_config
    ),
];
