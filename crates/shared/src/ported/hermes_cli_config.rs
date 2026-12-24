//! `hermes_cli.config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config:is_uv_tool_install`
fn is_uv_tool_install(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.config:is_unsupported_install_method`
fn is_unsupported_install_method(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.config:format_unsupported_install_warning`
fn format_unsupported_install_warning(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("")) })
}

/// `hermes_cli.config:_env_var_policy_name`
fn env_var_policy_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let is_windows = locals.take("is_windows");
        let windows = if is_windows.is_none() {
            world.look_up("hermes_cli.config:_IS_WINDOWS").await?
        } else {
            is_windows.clone()
        };
        Ok(if world.is_true(&windows).await? {
            world.call(&key, "upper", Args::default()).await?
        } else {
            key.clone()
        })
    })
}

/// `hermes_cli.config:validate_env_var_name_for_write`
fn validate_env_var_name_for_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.config:_ENV_VAR_NAME_RE").await?,
                        "match",
                        Args::new([key.clone()]),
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
                        let mut shown_1 = String::new();
                        shown_1.push_str("Invalid environment variable name: ");
                        shown_1 += &shown(world, &key, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let policy_name = call(
            world,
            "hermes_cli.config:_env_var_policy_name",
            Args::new([key.clone()]),
        )
        .await?;
        let launch_env = world
            .look_up("hermes_cli.auth_external_process:env_writer_launch_denylist")
            .await?;
        if (contains(
            world,
            &world
                .look_up("hermes_cli.config:_ENV_VAR_NAME_DENYLIST")
                .await?,
            &policy_name,
        )
        .await?)
            || (contains(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([
                        world
                            .look_up("hermes_cli.config:_env_var_policy_name")
                            .await?,
                        world.call(&launch_env, "__call__", Args::default()).await?,
                    ]),
                )
                .await?,
                &policy_name,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &policy_name,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.config:_ENV_VAR_NAME_DENY_PREFIXES")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Environment variable ");
shown_2 += &shown(world, &key, 'r', "").await?;
shown_2.push_str(" is on the writer denylist. Names that influence subprocess execution (LD_PRELOAD, PYTHONPATH, PATH, EDITOR, ...) or Hermes runtime location and security policy (HERMES_HOME, HERMES_YOLO_MODE, ...) cannot be persisted via the env writer. If you really need this, edit ~/.hermes/.env directly.");
Val::from(shown_2) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:get_managed_update_command`
fn get_managed_update_command(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(
            if contains(
                world,
                &world
                    .look_up("hermes_cli.config:_NIX_MANAGED_SYSTEMS")
                    .await?,
                &call(
                    world,
                    "hermes_cli.config:get_managed_system",
                    Args::default(),
                )
                .await?,
            )
            .await?
            {
                world.look_up("hermes_cli.config:_NIX_UPDATE_MSG").await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.config:_install_method_stamp`
fn install_method_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut method = Val::None;
        let mut done_1 = block(async {
            method = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &path,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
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
        Ok(
            if contains(
                world,
                &world
                    .look_up("hermes_cli.config:_SUPPORTED_INSTALL_METHODS")
                    .await?,
                &method,
            )
            .await?
            {
                method.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.config:detect_install_method`
fn detect_install_method(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = if !project_root.is_none() {
            project_root.clone()
        } else {
            call(world, "hermes_cli.config:get_project_root", Args::default()).await?
        };
        let mut method = call(
            world,
            "hermes_cli.config:_install_method_stamp",
            Args::new([op(world, Op::Div, &root, &text(".install_method")).await?]),
        )
        .await?;
        if world.is_true(&method).await? {
            return Ok(method.clone());
        }
        method = call(
            world,
            "hermes_cli.config:_install_method_stamp",
            Args::new([op(
                world,
                Op::Div,
                &call(world, "hermes_cli.config:get_hermes_home", Args::default()).await?,
                &text(".install_method"),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&method).await?
            && !((equal(world, &method, &text("docker")).await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:_running_in_container",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?))
        {
            return Ok(method.clone());
        }
        let managed = call(
            world,
            "hermes_cli.config:get_managed_system",
            Args::default(),
        )
        .await?;
        if world.is_true(&managed).await? {
            return world
                .call(
                    &world.call(&managed, "lower", Args::default()).await?,
                    "replace",
                    Args::new([text(" "), text("-")]),
                )
                .await;
        }
        let mut done_1 = block(async {
            let resolved = world.call(&root, "resolve", Args::default()).await?;
            if (!equal(
                world,
                &resolved,
                &world.look_up("hermes_cli.config:_NIX_STORE").await?,
            )
            .await?)
                && (contains(
                    world,
                    &world.get(&resolved, "parents").await?,
                    &world.look_up("hermes_cli.config:_NIX_STORE").await?,
                )
                .await?)
            {
                return Ok(Flow::Return(text("nix")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let git_path = op(world, Op::Div, &root, &text(".git")).await?;
        let mut done_3 = block(async {
            if world
                .is_true(&world.call(&git_path, "is_dir", Args::default()).await?)
                .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &git_path,
                                                "read_text",
                                                Args::default().with("encoding", text("utf-8-sig")),
                                            )
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "startswith",
                                Args::new([text("gitdir:")]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(text("git")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(text("unknown"))
    })
}

/// `hermes_cli.config:_running_in_container`
fn running_in_container(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let is_container = world.look_up("hermes_constants:is_container").await?;
            return Ok(Flow::Return(
                world
                    .call(&is_container, "__call__", Args::default())
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.config:is_nix_install_method`
fn is_nix_install_method(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = locals.take("method");
        Ok(Val::Bool(
            (equal(world, &method, &text("nix")).await?)
                || (contains(
                    world,
                    &world
                        .look_up("hermes_cli.config:_NIX_MANAGED_SYSTEMS")
                        .await?,
                    &method,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.config:recommended_update_command_for_method`
fn recommended_update_command_for_method(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = locals.take("method");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:is_nix_install_method",
                    Args::new([method.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world.look_up("hermes_cli.config:_NIX_UPDATE_MSG").await;
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.config:_UPDATE_COMMAND_BY_METHOD")
                    .await?,
                "get",
                Args::new([method.clone(), text("hermes update")]),
            )
            .await
    })
}

/// `hermes_cli.config:recommended_update_command`
fn recommended_update_command(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.config:get_managed_update_command",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.config:recommended_update_command_for_method",
                    Args::new([call(
                        world,
                        "hermes_cli.config:detect_install_method",
                        Args::new([call(
                            world,
                            "hermes_cli.config:get_project_root",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.config:format_docker_update_message`
fn format_docker_update_message(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.config:_DOCKER_UPDATE_MESSAGE")
            .await
    })
}

/// `hermes_cli.config:format_managed_message`
fn format_managed_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let managed_system = {
            let first_1 = call(
                world,
                "hermes_cli.config:get_managed_system",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("a package manager")
            }
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("Cannot ");
            shown_2 += &shown(world, &action, ' ', "").await?;
            shown_2.push_str(": this Hermes installation is managed by ");
            shown_2 += &shown(world, &managed_system, ' ', "").await?;
            shown_2.push_str(".\nUse your package manager to upgrade or reinstall Hermes.");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.config:managed_error`
fn managed_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config:format_managed_message",
                Args::new([action.clone()]),
            )
            .await?])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:get_container_exec_info`
fn get_container_exec_info(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parse_container_mode = world
            .look_up("hermes_cli.main_container:parse_container_mode")
            .await?;
        let routing_off_at_launch = world
            .look_up("hermes_cli.main_container:routing_off_at_launch")
            .await?;
        if world
            .is_true(
                &world
                    .call(&routing_off_at_launch, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([
                    op(
                        world,
                        Op::Div,
                        &call(world, "hermes_cli.config:get_hermes_home", Args::default()).await?,
                        &text(".container-mode"),
                    )
                    .await?,
                    text("r"),
                ])
                .with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(&parse_container_mode, "__call__", Args::new([f.clone()]))
                        .await?,
                ));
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
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:NotADirectoryError")?,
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

/// `hermes_cli.config:require_parseable_user_config`
fn require_parseable_user_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ignore_user_config = locals.take("ignore_user_config");
        if world.is_true(&ignore_user_config).await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:user_config_ignored",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let config_path = call(world, "hermes_cli.config:get_config_path", Args::default()).await?;
        let mut data = Val::None;
        let mut parse_error = Val::None;
        let mut done_1 = block(async {
            data = call(
                world,
                "hermes_cli.config:read_config_doc",
                Args::new([config_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    parse_error = exc.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                if data.is_none()
                    || world
                        .is_instance(&data, &world.name("builtins:dict")?)
                        .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                parse_error = call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("top-level YAML value must be a mapping, got ");
                        shown_3 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([data.clone()]))
                                        .await?,
                                    "__name__",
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
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let backup_config = world
            .look_up("hermes_cli.config_backups:backup_config")
            .await?;
        let backup_path = world
            .call(
                &backup_config,
                "__call__",
                Args::new([config_path.clone(), text("corrupt")]),
            )
            .await?;
        let where_ = call(
            world,
            "hermes_cli.config:_yaml_error_location",
            Args::new([parse_error.clone()]),
        )
        .await?;
        let mut message = {
            let mut shown_4 = String::new();
            shown_4.push_str("Hermes stopped because your settings file (");
            shown_4 += &shown(world, &config_path, ' ', "").await?;
            shown_4.push_str(") has a formatting error");
            shown_4 += &shown(
                world,
                &if world.is_true(&where_).await? {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str(" at ");
                        shown_5 += &shown(world, &where_, ' ', "").await?;
                        Val::from(shown_5)
                    }
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_4.push_str(". Fix it with `hermes config edit` and check with `hermes config check`, or add --ignore-user-config to run once with default settings.");
            Val::from(shown_4)
        };
        if !backup_path.is_none() {
            message = change(world, Op::Add, &message, &{
                let mut shown_6 = String::new();
                shown_6.push_str(" A copy of the broken file is at ");
                shown_6 += &shown(world, &backup_path, ' ', "").await?;
                shown_6.push_str(".");
                Val::from(shown_6)
            })
            .await?;
        }
        message = change(world, Op::Add, &message, &{
            let mut shown_7 = String::new();
            shown_7.push_str(" Details: ");
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.config:_yaml_error_details",
                    Args::new([parse_error.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_7)
        })
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.config:logger").await?,
                "error",
                Args::new([message.clone()]),
            )
            .await?;
        return Err(raised_from(
            world,
            &call(
                world,
                "hermes_cli.config:InvalidUserConfigError",
                Args::new([message.clone()]),
            )
            .await?,
            &parse_error,
        )
        .await);
    })
}

/// `hermes_cli.config:seed_config_file`
fn seed_config_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let mut template = locals.take("template");
        template = {
            let first_1 = template.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                op(
                    world,
                    Op::Div,
                    &call(world, "hermes_cli.config:get_project_root", Args::default()).await?,
                    &text("cli-config.yaml.example"),
                )
                .await?
            }
        };
        world
            .call(
                &world.get(&config_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if world
            .is_true(&world.call(&template, "exists", Args::default()).await?)
            .await?
        {
            call(
                world,
                "shutil:copy2",
                Args::new([template.clone(), config_path.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.config:_secure_file",
                Args::new([config_path.clone()]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.config:save_config",
            Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?]),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.config:get_missing_env_vars`
fn get_missing_env_vars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let required_only = locals.take("required_only");
        let groups = list(vec![Val::tuple([
            world.look_up("hermes_cli.config:REQUIRED_ENV_VARS").await?,
            Val::Bool(true),
        ])]);
        if !world.is_true(&required_only).await? {
            world
                .call(
                    &groups,
                    "append",
                    Args::new([Val::tuple([
                        world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                        Val::Bool(false),
                    ])]),
                )
                .await?;
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &groups).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let table = part_4;
                let is_required = part_5;
                let mut each_6 =
                    Each::of(world, &world.call(&table, "items", Args::default()).await?).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let var_name = part_8;
                    let info = part_9;
                    if !(!(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config:get_env_value",
                                Args::new([var_name.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push({
                        let new_10 = NewDict::default();
                        new_10.put(text("name"), var_name.clone());
                        new_10.all(&info, world).await?;
                        new_10.put(text("is_required"), is_required.clone());
                        new_10.done()
                    });
                }
            }
            all_1
        }))
    })
}

/// `hermes_cli.config:_split_key_path`
fn split_key_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let parts = list(vec![]);
        let mut current = list(vec![]);
        let mut i = Val::Int(0);
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([key.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let ch = item(world, &key, &i).await?;
            if (equal(world, &ch, &text("\\")).await?)
                && (equal(
                    world,
                    &item(
                        world,
                        &key,
                        &slice(
                            world,
                            op(world, Op::Add, &i, &Val::Int(1)).await?,
                            op(world, Op::Add, &i, &Val::Int(2)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("."),
                )
                .await?)
            {
                world
                    .call(&current, "append", Args::new([text(".")]))
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
                continue;
            }
            if equal(world, &ch, &text(".")).await? {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([world
                            .call(&text(""), "join", Args::new([current.clone()]))
                            .await?]),
                    )
                    .await?;
                current = list(vec![]);
            } else {
                world
                    .call(&current, "append", Args::new([ch.clone()]))
                    .await?;
            }
            i = change(world, Op::Add, &i, &Val::Int(1)).await?;
        }
        world
            .call(
                &parts,
                "append",
                Args::new([world
                    .call(&text(""), "join", Args::new([current.clone()]))
                    .await?]),
            )
            .await?;
        Ok(parts.clone())
    })
}

/// `hermes_cli.config:_greedy_literal_match`
fn greedy_literal_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let parts = locals.take("parts");
        if !(world
            .is_instance(&container, &world.name("builtins:dict")?)
            .await?)
            || !world.is_true(&parts).await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        call(world, "builtins:len", Args::new([parts.clone()])).await?,
                        Val::Int(0),
                        Val::Int(-1),
                    ]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let n = thing_4;
                if !(contains(
                    world,
                    &container,
                    &world
                        .call(
                            &text("."),
                            "join",
                            Args::new([item(
                                world,
                                &parts,
                                &slice(world, Val::None, n.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(Val::tuple([
                    world
                        .call(
                            &text("."),
                            "join",
                            Args::new([item(
                                world,
                                &parts,
                                &slice(world, Val::None, n.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    n.clone(),
                ]));
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.config:_phantom_sibling`
fn phantom_sibling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let part = locals.take("part");
        if !(world
            .is_instance(&container, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let prefix = op(world, Op::Add, &part, &text(".")).await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &container).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if !(world.is_instance(&k, &world.name("builtins:str")?).await?
                    && world
                        .is_true(
                            &world
                                .call(&k, "startswith", Args::new([prefix.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                found_1 = Some(k.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.config:_set_nested`
fn set_nested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let dotted_key = locals.take("dotted_key");
        let value = locals.take("value");
        let parts = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([dotted_key.clone()]),
        )
        .await?;
        let mut current = config.clone();
        let mut i = Val::Int(0);
        let mut part = Val::None;
        let mut match_ = Val::None;
        let mut key = Val::None;
        let mut consumed = Val::None;
        let mut shadowed = Val::None;
        let mut escaped = Val::None;
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let remaining = item(
                world,
                &parts,
                &slice(world, i.clone(), Val::None, Val::None).await?,
            )
            .await?;
            let at_leaf = Val::Bool(
                equal(
                    world,
                    &call(world, "builtins:len", Args::new([remaining.clone()])).await?,
                    &Val::Int(1),
                )
                .await?,
            );
            if world
                .is_instance(&current, &world.name("builtins:list")?)
                .await?
            {
                part = item(world, &remaining, &Val::Int(0)).await?;
                if world.is_true(&at_leaf).await? {
                    let new_1 = value.clone();
                    put_item(
                        world,
                        &current,
                        &call(world, "builtins:int", Args::new([part.clone()])).await?,
                        new_1,
                    )
                    .await?;
                    return Ok(Val::None);
                }
                let mut done_2 = block(async {
                    current = item(
                        world,
                        &current,
                        &call(world, "builtins:int", Args::new([part.clone()])).await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(
                        world,
                        &error_3,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_2 = block(async {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "builtins:TypeError",
                                    Args::new([{
                                        let mut shown_4 = String::new();
                                        shown_4.push_str("Cannot navigate into list at key ");
                                        shown_4 += &shown(world, &dotted_key, 'r', "").await?;
                                        shown_4.push_str(": segment ");
                                        shown_4 += &shown(world, &part, 'r', "").await?;
                                        shown_4.push_str(" is not a numeric index");
                                        Val::from(shown_4)
                                    }]),
                                )
                                .await?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            } else if world
                .is_instance(&current, &world.name("builtins:dict")?)
                .await?
            {
                match_ = call(
                    world,
                    "hermes_cli.config:_greedy_literal_match",
                    Args::new([current.clone(), remaining.clone()]),
                )
                .await?;
                if !match_.is_none() {
                    let [part_5, part_6] = unpack(world, &match_).await?;
                    key = part_5;
                    consumed = part_6;
                    if equal(
                        world,
                        &op(world, Op::Add, &i, &consumed).await?,
                        &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    )
                    .await?
                    {
                        put_item(world, &current, &key, value.clone()).await?;
                        return Ok(Val::None);
                    }
                    if !(world
                        .is_instance(
                            &world
                                .call(&current, "get", Args::new([key.clone()]))
                                .await?,
                            &Val::tuple([
                                world.name("builtins:dict")?,
                                world.name("builtins:list")?,
                            ]),
                        )
                        .await?)
                    {
                        put_item(world, &current, &key, NewDict::default().done()).await?;
                    }
                    current = item(world, &current, &key).await?;
                    i = change(world, Op::Add, &i, &consumed).await?;
                    continue;
                }
                part = item(world, &remaining, &Val::Int(0)).await?;
                if world.is_true(&at_leaf).await? {
                    put_item(world, &current, &part, value.clone()).await?;
                    return Ok(Val::None);
                }
                shadowed = call(
                    world,
                    "hermes_cli.config:_phantom_sibling",
                    Args::new([current.clone(), part.clone()]),
                )
                .await?;
                if !shadowed.is_none() {
                    escaped = world
                        .call(&shadowed, "replace", Args::new([text("."), text("\\.")]))
                        .await?;
                    return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Refusing to create nested key ");
shown_7 += &shown(world, &part, 'r', "").await?;
shown_7.push_str(" in ");
shown_7 += &shown(world, &dotted_key, 'r', "").await?;
shown_7.push_str(": the mapping already contains a literal key ");
shown_7 += &shown(world, &shadowed, 'r', "").await?;
shown_7.push_str(" that contains a dot. If you meant that key, escape its dots with a backslash (e.g. ");
shown_7 += &shown(world, &escaped, ' ', "").await?;
shown_7.push_str(").");
Val::from(shown_7) }])).await?).await);
                }
                current = world
                    .call(
                        &current,
                        "setdefault",
                        Args::new([part.clone(), NewDict::default().done()]),
                    )
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("Cannot navigate into ");
                            shown_8 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([current.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(" at key ");
                            shown_8 += &shown(world, &dotted_key, 'r', "").await?;
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:clear_model_endpoint_credentials`
fn clear_model_endpoint_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_cfg = locals.take("model_cfg");
        let clear_api_key = locals.take("clear_api_key");
        let clear_api_mode = locals.take("clear_api_mode");
        let clear_base_url = locals.take("clear_base_url");
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(model_cfg.clone());
        }
        if world.is_true(&clear_api_key).await? {
            world
                .call(&model_cfg, "pop", Args::new([text("api_key"), Val::None]))
                .await?;
            world
                .call(&model_cfg, "pop", Args::new([text("api"), Val::None]))
                .await?;
            world
                .call(&model_cfg, "pop", Args::new([text("key_env"), Val::None]))
                .await?;
            world
                .call(
                    &model_cfg,
                    "pop",
                    Args::new([text("api_key_env"), Val::None]),
                )
                .await?;
        }
        if world.is_true(&clear_api_mode).await? {
            world
                .call(&model_cfg, "pop", Args::new([text("api_mode"), Val::None]))
                .await?;
        }
        if world.is_true(&clear_base_url).await? {
            world
                .call(&model_cfg, "pop", Args::new([text("base_url"), Val::None]))
                .await?;
        }
        Ok(model_cfg.clone())
    })
}

/// `hermes_cli.config:_locate_nested`
fn locate_nested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let parts = locals.take("parts");
        let parents = list(vec![]);
        let mut current = config.clone();
        let mut i = Val::Int(0);
        let mut key = Val::None;
        let mut consumed = Val::None;
        let mut match_ = Val::None;
        loop {
            let remaining = item(
                world,
                &parts,
                &slice(world, i.clone(), Val::None, Val::None).await?,
            )
            .await?;
            if world
                .is_instance(&current, &world.name("builtins:list")?)
                .await?
            {
                let mut done_1 = block(async {
                    key = call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &remaining, &Val::Int(0)).await?]),
                    )
                    .await?;
                    item(world, &current, &key).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(
                        world,
                        &error_2,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                            world.name("builtins:IndexError")?,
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
                    Flow::Break | Flow::Continue => continue,
                }
                consumed = Val::Int(1);
            } else if world
                .is_instance(&current, &world.name("builtins:dict")?)
                .await?
            {
                match_ = call(
                    world,
                    "hermes_cli.config:_greedy_literal_match",
                    Args::new([current.clone(), remaining.clone()]),
                )
                .await?;
                if match_.is_none() {
                    return Ok(Val::None);
                }
                let [part_3, part_4] = unpack(world, &match_).await?;
                key = part_3;
                consumed = part_4;
            } else {
                return Ok(Val::None);
            }
            i = change(world, Op::Add, &i, &consumed).await?;
            if equal(
                world,
                &i,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            )
            .await?
            {
                return Ok(Val::tuple([parents.clone(), current.clone(), key.clone()]));
            }
            world
                .call(
                    &parents,
                    "append",
                    Args::new([Val::tuple([current.clone(), key.clone()])]),
                )
                .await?;
            current = item(world, &current, &key).await?;
        }
    })
}

/// `hermes_cli.config:_get_nested`
fn get_nested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let dotted_key = locals.take("dotted_key");
        let loc = call(
            world,
            "hermes_cli.config:_locate_nested",
            Args::new([
                config.clone(),
                call(
                    world,
                    "hermes_cli.config:_split_key_path",
                    Args::new([dotted_key.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        if loc.is_none() {
            return world.look_up("hermes_cli.config:_MISSING").await;
        }
        let [part_1, part_2, part_3] = unpack(world, &loc).await?;
        let _unused = part_1;
        let container = part_2;
        let key = part_3;
        item(world, &container, &key).await
    })
}

/// `hermes_cli.config:_unset_nested`
fn unset_nested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let dotted_key = locals.take("dotted_key");
        let loc = call(
            world,
            "hermes_cli.config:_locate_nested",
            Args::new([
                config.clone(),
                call(
                    world,
                    "hermes_cli.config:_split_key_path",
                    Args::new([dotted_key.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        if loc.is_none() {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3] = unpack(world, &loc).await?;
        let parents = part_1;
        let mut current = part_2;
        let key = part_3;
        remove_item(world, &current, &key).await?;
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([parents.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let parent = part_6;
            let part = part_7;
            if !equal(world, &current, &NewDict::default().done()).await? {
                break;
            }
            remove_item(world, &parent, &part).await?;
            current = parent.clone();
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config:_format_config_get_value`
fn format_config_get_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let as_json = locals.take("as_json");
        if world.is_true(&as_json).await? {
            return call(
                world,
                "json:dumps",
                Args::new([value.clone()]).with("ensure_ascii", Val::Bool(false)),
            )
            .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(if world.is_true(&value).await? {
                text("true")
            } else {
                text("false")
            });
        }
        if value.is_none() {
            return Ok(text("null"));
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
            )
            .await?
        {
            return world
                .call(
                    &world
                        .call(
                            &world.look_up("hermes_cli.config:yaml").await?,
                            "safe_dump",
                            Args::new([value.clone()]).with("sort_keys", Val::Bool(false)),
                        )
                        .await?,
                    "rstrip",
                    Args::default(),
                )
                .await;
        }
        call(world, "builtins:str", Args::new([value.clone()])).await
    })
}

/// `hermes_cli.config:get_missing_config_fields`
fn get_missing_config_fields(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skip_deep_merge = Shared::of(
            world
                .look_up("hermes_cli.moa_config:skip_deep_merge")
                .await?,
        );
        let missing = Shared::of(list(vec![]));
        let check = Shared::of(Val::None);
        check.set(world.closure(
            "hermes_cli.config:get_missing_config_fields.<locals>._check",
            &[],
            get_missing_config_fields_check,
            vec![
                Param {
                    name: "defaults",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "current",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "prefix",
                    kind: "",
                    default: Some(text("")),
                },
            ],
            &[
                ("_check", &check),
                ("missing", &missing),
                ("skip_deep_merge", &skip_deep_merge),
            ],
        ));
        world
            .call(
                &check.get(),
                "__call__",
                Args::new([
                    world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?,
                    call(world, "hermes_cli.config:load_config", Args::default()).await?,
                ]),
            )
            .await?;
        Ok(missing.get())
    })
}

/// `hermes_cli.config:get_missing_config_fields.<locals>._check`
fn get_missing_config_fields_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let defaults = locals.take("defaults");
        let current = locals.take("current");
        let prefix = locals.take("prefix");
        let check = locals.shared("_check");
        let missing = locals.shared("missing");
        let skip_deep_merge = locals.shared("skip_deep_merge");
        let mut each_1 = Each::of(
            world,
            &world.call(&defaults, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let default_value = part_4;
            if world
                .is_true(
                    &world
                        .call(&key, "startswith", Args::new([text("_")]))
                        .await?,
                )
                .await?
            {
                continue;
            }
            let full_key = if !world.is_true(&prefix).await? {
                key.clone()
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &prefix, ' ', "").await?;
                    shown_5.push_str(".");
                    shown_5 += &shown(world, &key, ' ', "").await?;
                    Val::from(shown_5)
                }
            };
            if !contains(world, &current, &key).await? {
                world
                    .call(
                        &missing.get(),
                        "append",
                        Args::new([{
                            let new_6 = NewDict::default();
                            new_6.put(text("key"), full_key.clone());
                            new_6.put(text("default"), default_value.clone());
                            new_6.put(text("description"), {
                                let mut shown_7 = String::new();
                                shown_7.push_str("New config option: ");
                                shown_7 += &shown(world, &full_key, ' ', "").await?;
                                Val::from(shown_7)
                            });
                            new_6.done()
                        }]),
                    )
                    .await?;
            } else if world
                .is_instance(&default_value, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(
                        &world
                            .call(&current, "get", Args::new([key.clone()]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &skip_deep_merge.get(),
                                "__call__",
                                Args::new([prefix.clone(), key.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &check.get(),
                        "__call__",
                        Args::new([
                            default_value.clone(),
                            item(world, &current, &key).await?,
                            full_key.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:get_missing_skill_config_vars`
fn get_missing_skill_config_vars(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut discover_all_skill_config_vars = Val::None;
        let mut skill_config_prefix = Val::None;
        let mut done_1 = block(async {
            discover_all_skill_config_vars = world
                .look_up("agent.skill_utils:discover_all_skill_config_vars")
                .await?;
            skill_config_prefix = world
                .look_up("agent.skill_utils:SKILL_CONFIG_PREFIX")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        let mut all_vars = Val::None;
        let mut done_3 = block(async {
            all_vars = world
                .call(&discover_all_skill_config_vars, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.config:logger").await?,
                            "debug",
                            Args::new([
                                text("discover_all_skill_config_vars failed: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&all_vars).await? {
            return Ok(list(vec![]));
        }
        let config = call(world, "hermes_cli.config:load_config", Args::default()).await?;
        let values = world
            .iterator(&list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &all_vars).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let var = thing_7;
                    all_5.push(Val::tuple([
                        var.clone(),
                        call(
                            world,
                            "hermes_cli.config:cfg_get",
                            Args::new([config.clone()])
                                .all(
                                    &world
                                        .call(
                                            &{
                                                let mut shown_8 = String::new();
                                                shown_8 +=
                                                    &shown(world, &skill_config_prefix, ' ', "")
                                                        .await?;
                                                shown_8.push_str(".");
                                                shown_8 += &shown(
                                                    world,
                                                    &item(world, &var, &text("key")).await?,
                                                    ' ',
                                                    "",
                                                )
                                                .await?;
                                                Val::from(shown_8)
                                            },
                                            "split",
                                            Args::new([text(".")]),
                                        )
                                        .await?,
                                    world,
                                )
                                .await?,
                        )
                        .await?,
                    ]));
                }
                all_5
            }))
            .await?;
        Ok(list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &values).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let var = part_12;
                let v = part_13;
                if !(v.is_none()
                    || (world.is_instance(&v, &world.name("builtins:str")?).await?
                        && !(world
                            .is_true(&world.call(&v, "strip", Args::default()).await?)
                            .await?)))
                {
                    continue;
                }
                all_9.push(var.clone());
            }
            all_9
        }))
    })
}

/// `hermes_cli.config:_require_fields`
fn require_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let issues = locals.take("issues");
        let entry = locals.take("entry");
        let label = locals.take("label");
        let fields = locals.take("fields");
        let suffix = locals.take("suffix");
        let mut each_1 = Each::of(world, &fields).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let field = part_3;
            let hint = part_4;
            if !(world
                .is_true(
                    &world
                        .call(&entry, "get", Args::new([field.clone()]))
                        .await?,
                )
                .await?)
            {
                call(
                    world,
                    "hermes_cli.config:_issue",
                    Args::new([
                        issues.clone(),
                        text("warning"),
                        {
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &label, ' ', "").await?;
                            shown_5.push_str(" is missing '");
                            shown_5 += &shown(world, &field, ' ', "").await?;
                            shown_5.push_str("' field");
                            shown_5 += &shown(world, &suffix, ' ', "").await?;
                            Val::from(shown_5)
                        },
                        hint.clone(),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_validate_entry_list`
fn validate_entry_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let label = locals.take("label");
        let issues = locals.take("issues");
        let fields = locals.take("fields");
        let non_dict = locals.take("non_dict");
        let [part_1, part_2, part_3] = unpack(world, &non_dict).await?;
        let severity = part_1;
        let message = part_2;
        let hint = part_3;
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([entries.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let i = part_6;
            let entry = part_7;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                call(
                    world,
                    "hermes_cli.config:_issue",
                    Args::new([
                        issues.clone(),
                        severity.clone(),
                        world
                            .call(
                                &message,
                                "format",
                                Args::default().with("i", i.clone()).with(
                                    "type",
                                    world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([entry.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                ),
                            )
                            .await?,
                        hint.clone(),
                    ]),
                )
                .await?;
            } else {
                call(
                    world,
                    "hermes_cli.config:_require_fields",
                    Args::new([
                        issues.clone(),
                        entry.clone(),
                        {
                            let mut shown_8 = String::new();
                            shown_8 += &shown(world, &label, ' ', "").await?;
                            shown_8.push_str("[");
                            shown_8 += &shown(world, &i, ' ', "").await?;
                            shown_8.push_str("]");
                            Val::from(shown_8)
                        },
                        fields.clone(),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_validate_custom_providers`
fn validate_custom_providers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cp = locals.take("cp");
        let issues = locals.take("issues");
        if world
            .is_instance(&cp, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("error"), text("custom_providers is a dict — it must be a YAML list (items prefixed with '-')"), world.look_up("hermes_cli.config:_CP_LIST_HINT").await?])).await?;
            let suspicious = op(
                world,
                Op::And,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.call(&cp, "keys", Args::default()).await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.config:_CUSTOM_PROVIDER_LIKE_FIELDS")
                    .await?,
            )
            .await?;
            if world.is_true(&suspicious).await? {
                call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("warning"), { let mut shown_1 = String::new();
shown_1.push_str("Root-level keys ");
shown_1 += &shown(world, &call(world, "builtins:sorted", Args::new([suspicious.clone()])).await?, ' ', "").await?;
shown_1.push_str(" look like custom_providers entry fields");
Val::from(shown_1) }, text("These should be indented under a '- name: ...' list entry, not at root level")])).await?;
            }
        } else if world
            .is_instance(&cp, &world.name("builtins:list")?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:_validate_entry_list",
                Args::new([
                    cp.clone(),
                    text("custom_providers"),
                    issues.clone(),
                    world
                        .look_up("hermes_cli.config:_CP_REQUIRED_FIELDS")
                        .await?,
                ])
                .with(
                    "non_dict",
                    Val::tuple([
                        text("warning"),
                        text("custom_providers[{i}] is not a dict (got {type})"),
                        text("Each entry should have at minimum: name, base_url"),
                    ]),
                ),
            )
            .await?;
        } else {
            call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("error"), { let mut shown_2 = String::new();
shown_2.push_str("custom_providers is a ");
shown_2 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([cp.clone()])).await?, "__name__").await?, ' ', "").await?;
shown_2.push_str(" — it must be a YAML list (items prefixed with '-'); legacy custom_providers entries are ignored until it is");
Val::from(shown_2) }, world.look_up("hermes_cli.config:_CP_LIST_HINT").await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_validate_fallback_model`
fn validate_fallback_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fb = locals.take("fb");
        let issues = locals.take("issues");
        if world
            .is_instance(&fb, &world.name("builtins:list")?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:_validate_entry_list",
                Args::new([
                    fb.clone(),
                    text("fallback_model"),
                    issues.clone(),
                    world
                        .look_up("hermes_cli.config:_FB_REQUIRED_FIELDS")
                        .await?,
                ])
                .with(
                    "non_dict",
                    Val::tuple([
                        text("error"),
                        text("fallback_model[{i}] should be a dict, got {type}"),
                        text("Each entry needs provider + model"),
                    ]),
                ),
            )
            .await?;
        } else if !(world
            .is_instance(&fb, &world.name("builtins:dict")?)
            .await?)
        {
            call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("error"), { let mut shown_1 = String::new();
shown_1.push_str("fallback_model should be a dict with 'provider' and 'model', got ");
shown_1 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([fb.clone()])).await?, "__name__").await?, ' ', "").await?;
Val::from(shown_1) }, text("Change to:\n  fallback_model:\n    provider: openrouter\n    model: anthropic/claude-sonnet-4")])).await?;
        } else if world.is_true(&fb).await? {
            call(
                world,
                "hermes_cli.config:_require_fields",
                Args::new([
                    issues.clone(),
                    fb.clone(),
                    text("fallback_model"),
                    world
                        .look_up("hermes_cli.config:_FB_SINGLE_REQUIRED_FIELDS")
                        .await?,
                ])
                .with("suffix", text(" — fallback will be disabled")),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:validate_config_structure`
fn validate_config_structure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        if config.is_none() {
            let mut done_1 = block(async {
                config = call(world, "hermes_cli.config:load_config", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        let config_load_issue = world
                            .look_up("hermes_cli.config_home:config_load_issue")
                            .await?;
                        return Ok(Flow::Return(list(vec![
                            world
                                .call(&config_load_issue, "__call__", Args::new([exc.clone()]))
                                .await?,
                        ])));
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
        let validate_registered_sections = world
            .look_up("hermes_cli.config_schema:validate_registered_sections")
            .await?;
        let validate_quoted_containers = world
            .look_up("hermes_cli.config_value_checks:_validate_quoted_containers")
            .await?;
        let validate_timezone = world
            .look_up("hermes_cli.config_value_checks:_validate_timezone")
            .await?;
        let validate_voice = world
            .look_up("hermes_cli.config_value_checks:_validate_voice")
            .await?;
        let issues = list(vec![]);
        world
            .call(
                &validate_voice,
                "__call__",
                Args::new([config.clone(), issues.clone()]),
            )
            .await?;
        world
            .call(
                &validate_timezone,
                "__call__",
                Args::new([config.clone(), issues.clone()]),
            )
            .await?;
        world
            .call(
                &issues,
                "extend",
                Args::new([world
                    .call(
                        &validate_registered_sections,
                        "__call__",
                        Args::new([config.clone()]),
                    )
                    .await?]),
            )
            .await?;
        let cp = world
            .call(&config, "get", Args::new([text("custom_providers")]))
            .await?;
        let fb = world
            .call(&config, "get", Args::new([text("fallback_model")]))
            .await?;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    cp.clone(),
                    world
                        .look_up("hermes_cli.config:_validate_custom_providers")
                        .await?,
                ]),
                Val::tuple([
                    fb.clone(),
                    world
                        .look_up("hermes_cli.config:_validate_fallback_model")
                        .await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let value = part_5;
            let validator = part_6;
            if !value.is_none() {
                world
                    .call(
                        &validator,
                        "__call__",
                        Args::new([value.clone(), issues.clone()]),
                    )
                    .await?;
            }
        }
        if world
            .is_instance(&cp, &world.name("builtins:dict")?)
            .await?
            && (!contains(world, &config, &text("fallback_model")).await?)
            && (contains(
                world,
                &{
                    let first_7 = cp.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        NewDict::default().done()
                    }
                },
                &text("fallback_model"),
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.config:_issue",
                Args::new([
                    issues.clone(),
                    text("error"),
                    text("fallback_model appears inside custom_providers instead of at root level"),
                    text("Move fallback_model to the top level of config.yaml (no indentation)"),
                ]),
            )
            .await?;
        }
        if world.is_true(&cp).await?
            && !(world
                .is_true(
                    &world
                        .call(&config, "get", Args::new([text("model")]))
                        .await?,
                )
                .await?)
        {
            call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("warning"), text("custom_providers defined but no 'model' section — Hermes won't know which provider to use"), text("Add a model section:\n  model:\n    provider: custom\n    default: your-model-name\n    base_url: https://...")])).await?;
        }
        let mut each_8 = Each::of(world, &config).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let key = thing_9;
            if !(world
                .is_true(
                    &world
                        .call(&key, "startswith", Args::new([text("_")]))
                        .await?,
                )
                .await?)
                && (!contains(
                    world,
                    &world.look_up("hermes_cli.config:_KNOWN_ROOT_KEYS").await?,
                    &key,
                )
                .await?)
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.config:_CUSTOM_PROVIDER_LIKE_FIELDS")
                        .await?,
                    &key,
                )
                .await?)
            {
                call(world, "hermes_cli.config:_issue", Args::new([issues.clone(), text("warning"), { let mut shown_10 = String::new();
shown_10.push_str("Root-level key '");
shown_10 += &shown(world, &key, ' ', "").await?;
shown_10.push_str("' looks misplaced — should it be under 'model:' or inside a 'custom_providers' entry?");
Val::from(shown_10) }, { let mut shown_11 = String::new();
shown_11.push_str("Move '");
shown_11 += &shown(world, &key, ' ', "").await?;
shown_11.push_str("' under the appropriate section");
Val::from(shown_11) }])).await?;
            }
        }
        world
            .call(
                &validate_quoted_containers,
                "__call__",
                Args::new([config.clone(), issues.clone()]),
            )
            .await?;
        Ok(issues.clone())
    })
}

/// `hermes_cli.config:print_config_warnings`
fn print_config_warnings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let mut issues = Val::None;
        let mut done_1 = block(async {
            issues = call(
                world,
                "hermes_cli.config:validate_config_structure",
                Args::new([config.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    issues = list(vec![]);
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
        if !world.is_true(&issues).await? {
            return Ok(Val::None);
        }
        let lines = list(vec![text(
            "\u{1b}[33m⚠ Config issues detected in config.yaml:\u{1b}[0m",
        )]);
        let mut each_3 = Each::of(world, &issues).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let ci = thing_4;
            let marker = if equal(world, &world.get(&ci, "severity").await?, &text("error")).await?
            {
                text("\u{1b}[31m✗\u{1b}[0m")
            } else {
                text("\u{1b}[33m⚠\u{1b}[0m")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("  ");
                        shown_5 += &shown(world, &marker, ' ', "").await?;
                        shown_5.push_str(" ");
                        shown_5 +=
                            &shown(world, &world.get(&ci, "message").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([text(
                    "  \u{1b}[2mRun 'hermes doctor' for fix suggestions.\u{1b}[0m",
                )]),
            )
            .await?;
        call(
            world,
            "sys:stderr.write",
            Args::new([op(
                world,
                Op::Add,
                &world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?,
                &text("\n\n"),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:warn_deprecated_cwd_env_vars`
fn warn_deprecated_cwd_env_vars(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut env_map = Val::None;
        let mut done_1 = block(async {
            env_map = call(world, "hermes_cli.config:load_env", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        let lines = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &Val::tuple([text("MESSAGING_CWD"), text("TERMINAL_CWD")]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let name = thing_4;
            let val = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&env_map, "get", Args::new([name.clone()]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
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
            if world.is_true(&val).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("  \u{1b}[33m⚠\u{1b}[0m ");
                            shown_6 += &shown(world, &name, ' ', "").await?;
                            shown_6.push_str("=");
                            shown_6 += &shown(world, &val, ' ', "").await?;
                            shown_6.push_str(" found in .env — this is deprecated.");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
        }
        if world.is_true(&lines).await? {
            let display_hermes_home = world
                .look_up("hermes_constants:display_hermes_home")
                .await?;
            let hint_path = world
                .call(&display_hermes_home, "__call__", Args::default())
                .await?;
            world
                .call(
                    &lines,
                    "insert",
                    Args::new([
                        Val::Int(0),
                        text("\u{1b}[33m⚠ Deprecated .env settings detected:\u{1b}[0m"),
                    ]),
                )
                .await?;
            world.call(&lines, "append", Args::new([text("  \u{1b}[2mMove to config.yaml instead:  terminal:\\n    cwd: /your/project/path\u{1b}[0m")])).await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("  \u{1b}[2mThen remove the old entries from ");
                        shown_7 += &shown(world, &hint_path, ' ', "").await?;
                        shown_7.push_str("/.env\u{1b}[0m");
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            call(
                world,
                "sys:stderr.write",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(&text("\n"), "join", Args::new([lines.clone()]))
                        .await?,
                    &text("\n\n"),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_persist_migration`
fn persist_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let hermes_applied_write = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:hermes_applied_write")
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:supports_file_tooling",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.config:get_config_backend",
                        Args::default(),
                    )
                    .await?,
                    "apply_in_memory",
                    Args::new([
                        world
                            .get(
                                &call(world, "hermes_cli.config:get_config_path", Args::default())
                                    .await?,
                                "parent",
                            )
                            .await?,
                        config.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let scope_1 = world
            .call(&hermes_applied_write, "__call__", Args::default())
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.config:save_config",
                Args::new([config.clone()]),
            )
            .await?;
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

/// `hermes_cli.config:_prompt_and_save_env`
fn prompt_and_save_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let info = locals.take("info");
        let prompt = locals.take("prompt");
        let results = locals.take("results");
        let value = if world
            .is_true(
                &world
                    .call(&info, "get", Args::new([text("password")]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config:masked_secret_prompt",
                Args::new([prompt.clone()]),
            )
            .await?
        } else {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.config:line_input",
                        Args::new([prompt.clone()]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        };
        if !world.is_true(&value).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.config:save_env_value",
            Args::new([name.clone(), value.clone()]),
        )
        .await?;
        world
            .call(
                &item(world, &results, &text("env_added")).await?,
                "append",
                Args::new([name.clone()]),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  ✓ Saved ");
                shown_1 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config:_ask_yes_no`
fn ask_yes_no(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        let mut answer = Val::None;
        let mut done_1 = block(async {
            answer = world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:input", Args::new([prompt.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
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
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    answer = text("n");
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
        Ok(Val::Bool(
            contains(
                world,
                &set(world, vec![text("y"), text("yes")]).await?,
                &answer,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.config:migrate_config`
fn migrate_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interactive = locals.take("interactive");
        let quiet = locals.take("quiet");
        let results = {
            let new_1 = NewDict::default();
            new_1.put(text("env_added"), list(vec![]));
            new_1.put(text("config_added"), list(vec![]));
            new_1.put(text("warnings"), list(vec![]));
            new_1.done()
        };
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:user_config_ignored",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &item(world, &results, &text("warnings")).await?,
                    "append",
                    Args::new([text(
                        "config.yaml is ignored (--ignore-user-config): not migrated",
                    )]),
                )
                .await?;
            return Ok(results.clone());
        }
        call(
            world,
            "hermes_cli.config:stamp_missing_config",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:read_config_version_stamp",
            Args::default().with("raise_on_parse_error", Val::Bool(true)),
        )
        .await?;
        let mut done_2 = block(async {
            let fixes = call(
                world,
                "hermes_cli.config:sanitize_env_file",
                Args::default(),
            )
            .await?;
            if world.is_true(&fixes).await? && !world.is_true(&quiet).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("  ✓ Normalized .env line formatting (");
                        shown_3 += &shown(world, &fixes, ' ', "").await?;
                        shown_3.push_str(" line(s) changed)");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let execute_migration_pass = world
            .look_up("hermes_cli.config_migrations:_execute_migration_pass")
            .await?;
        let commit_migration = world
            .look_up("hermes_cli.config_migrations:commit_migration")
            .await?;
        let finish_migration_effects = world
            .look_up("hermes_cli.config_migrations:finish_migration_effects")
            .await?;
        let prepare_readonly_home_for_migration_lock = world
            .look_up("hermes_cli.config_migrations:prepare_readonly_home_for_migration_lock")
            .await?;
        let effects = list(vec![]);
        let cfg_path = call(world, "hermes_cli.config:get_config_path", Args::default()).await?;
        let mut latest_ver = Val::None;
        let mut current_ver = Val::None;
        let mut newer = Val::None;
        let mut config = Val::None;
        let mut stamp_to = Val::None;
        let mut written = Val::None;
        let scope_5 = world.look_up("hermes_cli.config:_CONFIG_LOCK").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let take_file_lock = world
                .call(
                    &prepare_readonly_home_for_migration_lock,
                    "__call__",
                    Args::new([cfg_path.clone()]),
                )
                .await?;
            let scope_7 = if world.is_true(&take_file_lock).await? {
                call(
                    world,
                    "hermes_cli.config:_path_write_lock",
                    Args::new([cfg_path.clone(), text("config")]),
                )
                .await?
            } else {
                call(world, "hermes_cli.config:nullcontext", Args::default()).await?
            };
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                let [part_9, part_10] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.config:read_config_version_stamp",
                        Args::default().with("raise_on_parse_error", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
                let stamp = part_9;
                latest_ver = part_10;
                current_ver = if stamp.is_none() {
                    Val::Int(0)
                } else {
                    stamp.clone()
                };
                newer = Val::Bool(
                    !stamp.is_none()
                        && (ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_gt)
                            .await?),
                );
                let original =
                    call(world, "hermes_cli.config:read_raw_config", Args::default()).await?;
                let unreadable = Val::Bool(
                    world
                        .is_instance(
                            &original,
                            &world.look_up("hermes_cli.config:FailedConfigRead").await?,
                        )
                        .await?,
                );
                let [part_11, part_12, part_13] = unpack(
                    world,
                    &world
                        .call(
                            &execute_migration_pass,
                            "__call__",
                            Args::new([original.clone(), current_ver.clone(), latest_ver.clone()])
                                .with("has_explicit_version", Val::Bool(!stamp.is_none()))
                                .with(
                                    "read_error",
                                    if world.is_true(&unreadable).await? {
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([world.get(&original, "read_error").await?]),
                                        )
                                        .await?
                                    } else {
                                        Val::None
                                    },
                                )
                                .with("results", results.clone())
                                .with("effects", effects.clone())
                                .with("quiet", quiet.clone()),
                        )
                        .await?,
                )
                .await?;
                config = part_11;
                stamp_to = part_12;
                let refused_reason = part_13;
                if !refused_reason.is_none() {
                    call(
                        world,
                        "sys:stderr.write",
                        Args::new([{
                            let mut shown_14 = String::new();
                            shown_14.push_str("⚠ hermes config: ");
                            shown_14 += &shown(world, &refused_reason, ' ', "").await?;
                            shown_14.push_str("\n");
                            Val::from(shown_14)
                        }]),
                    )
                    .await?;
                    if !world.is_true(&quiet).await? {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15.push_str("  ⚠ ");
                                shown_15 += &shown(world, &refused_reason, ' ', "").await?;
                                Val::from(shown_15)
                            }]),
                        )
                        .await?;
                    }
                }
                world
                    .call(
                        &finish_migration_effects,
                        "__call__",
                        Args::new([effects.clone(), results.clone()]),
                    )
                    .await?;
                written = world
                    .call(
                        &commit_migration,
                        "__call__",
                        Args::new([
                            config.clone(),
                            original.clone(),
                            stamp_to.clone(),
                            current_ver.clone(),
                            unreadable.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.config:_warn_invalid_platform_toolsets",
            Args::new([config.clone(), results.clone(), quiet.clone()]),
        )
        .await?;
        if world.is_true(&written).await?
            && !stamp_to.is_none()
            && (ordered(world, &current_ver, &stamp_to, std::cmp::Ordering::is_lt).await?)
            && !world.is_true(&quiet).await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_16 = String::new();
                    shown_16.push_str("Config version: ");
                    shown_16 += &shown(world, &current_ver, ' ', "").await?;
                    shown_16.push_str(" → ");
                    shown_16 += &shown(world, &stamp_to, ' ', "").await?;
                    Val::from(shown_16)
                }]),
            )
            .await?;
        }
        let missing_env = call(
            world,
            "hermes_cli.config:get_missing_env_vars",
            Args::default().with("required_only", Val::Bool(true)),
        )
        .await?;
        let mut var = Val::None;
        if world.is_true(&missing_env).await? && !world.is_true(&quiet).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("\n⚠️  Missing required environment variables:")]),
            )
            .await?;
            let mut each_17 = Each::of(world, &missing_env).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                var = thing_18;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_19 = String::new();
                        shown_19.push_str("   • ");
                        shown_19 +=
                            &shown(world, &item(world, &var, &text("name")).await?, ' ', "")
                                .await?;
                        shown_19.push_str(": ");
                        shown_19 += &shown(
                            world,
                            &item(world, &var, &text("description")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_19)
                    }]),
                )
                .await?;
            }
        }
        if world.is_true(&interactive).await? && world.is_true(&missing_env).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("\nLet's configure them now:\n")]),
            )
            .await?;
            let mut each_20 = Each::of(world, &missing_env).await?;
            while let Some(thing_21) = each_20.next(world).await? {
                var = thing_21;
                if world
                    .is_true(&world.call(&var, "get", Args::new([text("url")])).await?)
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_22 = String::new();
                            shown_22.push_str("  Get your key at: ");
                            shown_22 +=
                                &shown(world, &item(world, &var, &text("url")).await?, ' ', "")
                                    .await?;
                            Val::from(shown_22)
                        }]),
                    )
                    .await?;
                }
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:_prompt_and_save_env",
                            Args::new([
                                item(world, &var, &text("name")).await?,
                                var.clone(),
                                {
                                    let mut shown_24 = String::new();
                                    shown_24.push_str("  ");
                                    shown_24 += &shown(
                                        world,
                                        &item(world, &var, &text("prompt")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_24.push_str(": ");
                                    Val::from(shown_24)
                                },
                                results.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &item(world, &results, &text("warnings")).await?,
                            "append",
                            Args::new([{
                                let mut shown_23 = String::new();
                                shown_23.push_str("Skipped ");
                                shown_23 += &shown(
                                    world,
                                    &item(world, &var, &text("name")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_23.push_str(" - some features may not work");
                                Val::from(shown_23)
                            }]),
                        )
                        .await?;
                }
                call(world, "builtins:print", Args::default()).await?;
            }
        }
        if world.is_true(&interactive).await? && !world.is_true(&quiet).await? {
            call(
                world,
                "hermes_cli.config:_offer_new_optional_env_vars",
                Args::new([current_ver.clone(), latest_ver.clone(), results.clone()]),
            )
            .await?;
        }
        world
            .call(
                &item(world, &results, &text("config_added")).await?,
                "extend",
                Args::new([list({
                    let mut all_25 = Vec::new();
                    let mut each_26 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.config:get_missing_config_fields",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_27) = each_26.next(world).await? {
                        let field = thing_27;
                        all_25.push(item(world, &field, &text("key")).await?);
                    }
                    all_25
                })]),
            )
            .await?;
        let missing_skill_config = call(
            world,
            "hermes_cli.config:get_missing_skill_config_vars",
            Args::default(),
        )
        .await?;
        if world.is_true(&missing_skill_config).await?
            && world.is_true(&interactive).await?
            && !world.is_true(&quiet).await?
            && !world.is_true(&newer).await?
        {
            call(
                world,
                "hermes_cli.config:_offer_skill_config_vars",
                Args::new([missing_skill_config.clone(), results.clone()]),
            )
            .await?;
        }
        Ok(results.clone())
    })
}

/// `hermes_cli.config:_warn_invalid_platform_toolsets`
fn warn_invalid_platform_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let results = locals.take("results");
        let quiet = locals.take("quiet");
        let mut done_1 = block(async {
            let saved_toolset_resolver = world
                .look_up("hermes_cli.toolset_validation:saved_toolset_resolver")
                .await?;
            let validate_platform_toolsets = world
                .look_up("hermes_cli.toolset_validation:validate_platform_toolsets")
                .await?;
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &validate_platform_toolsets,
                        "__call__",
                        Args::new([
                            world
                                .call(&config, "get", Args::new([text("platform_toolsets")]))
                                .await?,
                            world
                                .call(
                                    &saved_toolset_resolver,
                                    "__call__",
                                    Args::new([config.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let w = thing_3;
                world
                    .call(
                        &item(world, &results, &text("warnings")).await?,
                        "append",
                        Args::new([w.clone()]),
                    )
                    .await?;
                if !world.is_true(&quiet).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ⚠ ");
                            shown_4 += &shown(world, &w, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let ts_val_err = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.config:logger").await?,
                            "debug",
                            Args::new([
                                text("platform_toolsets validation skipped: %s"),
                                ts_val_err.clone(),
                            ]),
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

/// `hermes_cli.config:_offer_list`
fn offer_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let heading = locals.take("heading");
        let items = locals.take("items");
        let question = locals.take("question");
        call(world, "builtins:print", Args::new([heading.clone()])).await?;
        let mut each_1 = Each::of(world, &items).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("    • ");
                    shown_3 += &shown(world, &item_, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_ask_yes_no",
                    Args::new([question.clone()]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([text("  Set later with: hermes config set <key> <value>")]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config:_offer_new_optional_env_vars`
fn offer_new_optional_env_vars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_ver = locals.take("current_ver");
        let latest_ver = locals.take("latest_ver");
        let results = locals.take("results");
        let new_var_names = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(world, Op::Add, &current_ver, &Val::Int(1)).await?,
                    op(world, Op::Add, &latest_ver, &Val::Int(1)).await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ver = thing_2;
            world
                .call(
                    &new_var_names,
                    "update",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.config:ENV_VARS_BY_VERSION")
                                .await?,
                            "get",
                            Args::new([ver.clone(), list(vec![])]),
                        )
                        .await?]),
                )
                .await?;
        }
        let new_and_unset = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([new_var_names.clone()])).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let name_2 = thing_5;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:get_env_value",
                            Args::new([name_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                    && (contains(
                        world,
                        &world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                        &name_2,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(Val::tuple([
                    name_2.clone(),
                    item(
                        world,
                        &world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                        &name_2,
                    )
                    .await?,
                ]));
            }
            all_3
        });
        if !world.is_true(&new_and_unset).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:_offer_list",
                        Args::new([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("\n  ");
                                shown_6 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([new_and_unset.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_6.push_str(" new optional key(s) in this update:");
                                Val::from(shown_6)
                            },
                            list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &new_and_unset).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                                    let name_2 = part_10;
                                    let info_2 = part_11;
                                    all_7.push({
                                        let mut shown_12 = String::new();
                                        shown_12 += &shown(world, &name_2, ' ', "").await?;
                                        shown_12.push_str(" — ");
                                        shown_12 += &shown(
                                            world,
                                            &world
                                                .call(
                                                    &info_2,
                                                    "get",
                                                    Args::new([text("description"), text("")]),
                                                )
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_12)
                                    });
                                }
                                all_7
                            }),
                            text("  Configure new keys? [y/N]: "),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut each_13 = Each::of(world, &new_and_unset).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            let name = part_15;
            let info = part_16;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_17 = String::new();
                    shown_17.push_str("  ");
                    shown_17 += &shown(
                        world,
                        &world
                            .call(&info, "get", Args::new([text("description"), name.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_17)
                }]),
            )
            .await?;
            if world
                .is_true(&world.call(&info, "get", Args::new([text("url")])).await?)
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_18 = String::new();
                        shown_18.push_str("  Get your key at: ");
                        shown_18 +=
                            &shown(world, &item(world, &info, &text("url")).await?, ' ', "")
                                .await?;
                        Val::from(shown_18)
                    }]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.config:_prompt_and_save_env",
                Args::new([
                    name.clone(),
                    info.clone(),
                    {
                        let mut shown_19 = String::new();
                        shown_19.push_str("  ");
                        shown_19 += &shown(
                            world,
                            &world
                                .call(&info, "get", Args::new([text("prompt"), name.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_19.push_str(" (Enter to skip): ");
                        Val::from(shown_19)
                    },
                    results.clone(),
                ]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_offer_skill_config_vars`
fn offer_skill_config_vars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let missing_skill_config = locals.take("missing_skill_config");
        let results = locals.take("results");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_offer_list",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("\n  ");
                            shown_1 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([missing_skill_config.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(" skill setting(s) not configured:");
                            Val::from(shown_1)
                        },
                        list({
                            let mut all_2 = Vec::new();
                            let mut each_3 = Each::of(world, &missing_skill_config).await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let v = thing_4;
                                all_2.push({
                                    let mut shown_5 = String::new();
                                    shown_5 += &shown(
                                        world,
                                        &item(world, &v, &text("key")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str(" — ");
                                    shown_5 += &shown(
                                        world,
                                        &item(world, &v, &text("description")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str(" (from skill: ");
                                    shown_5 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &v,
                                                "get",
                                                Args::new([text("skill"), text("unknown")]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str(")");
                                    Val::from(shown_5)
                                });
                            }
                            all_2
                        }),
                        text("  Configure skill settings? [y/N]: "),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let config = call(world, "hermes_cli.config:read_raw_config", Args::default()).await?;
        let mut skill_config_prefix = Val::None;
        let mut done_6 = block(async {
            skill_config_prefix = world
                .look_up("agent.skill_utils:SKILL_CONFIG_PREFIX")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    skill_config_prefix = text("skills.config");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_8 = Each::of(world, &missing_skill_config).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let var = thing_9;
            let default = world
                .call(&var, "get", Args::new([text("default"), text("")]))
                .await?;
            let default_hint = if world.is_true(&default).await? {
                {
                    let mut shown_10 = String::new();
                    shown_10.push_str(" (default: ");
                    shown_10 += &shown(world, &default, ' ', "").await?;
                    shown_10.push_str(")");
                    Val::from(shown_10)
                }
            } else {
                text("")
            };
            let value = {
                let first_12 = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.config:line_input",
                            Args::new([{
                                let mut shown_13 = String::new();
                                shown_13.push_str("  ");
                                shown_13 += &shown(
                                    world,
                                    &item(world, &var, &text("prompt")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_13 += &shown(world, &default_hint, ' ', "").await?;
                                shown_13.push_str(": ");
                                Val::from(shown_13)
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_11 = default.clone();
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?
                }
            };
            if world.is_true(&value).await? {
                call(
                    world,
                    "hermes_cli.config:_set_nested",
                    Args::new([
                        config.clone(),
                        {
                            let mut shown_14 = String::new();
                            shown_14 += &shown(world, &skill_config_prefix, ' ', "").await?;
                            shown_14.push_str(".");
                            shown_14 +=
                                &shown(world, &item(world, &var, &text("key")).await?, ' ', "")
                                    .await?;
                            Val::from(shown_14)
                        },
                        value.clone(),
                    ]),
                )
                .await?;
                world
                    .call(
                        &item(world, &results, &text("config_added")).await?,
                        "append",
                        Args::new([item(world, &var, &text("key")).await?]),
                    )
                    .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("  ✓ Saved ");
                        shown_15 +=
                            &shown(world, &item(world, &var, &text("key")).await?, ' ', "").await?;
                        shown_15.push_str(" = ");
                        shown_15 += &shown(world, &value, ' ', "").await?;
                        Val::from(shown_15)
                    }]),
                )
                .await?;
            } else {
                world
                    .call(
                        &item(world, &results, &text("warnings")).await?,
                        "append",
                        Args::new([{
                            let mut shown_16 = String::new();
                            shown_16.push_str("Skipped ");
                            shown_16 +=
                                &shown(world, &item(world, &var, &text("key")).await?, ' ', "")
                                    .await?;
                            shown_16.push_str(" — skill '");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&var, "get", Args::new([text("skill"), text("?")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str("' may ask for it later");
                            Val::from(shown_16)
                        }]),
                    )
                    .await?;
            }
            call(world, "builtins:print", Args::default()).await?;
        }
        call(
            world,
            "hermes_cli.config:_persist_migration",
            Args::new([config.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_strip_dotted_keys`
fn strip_dotted_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let dotted_keys = locals.take("dotted_keys");
        let stripped = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &dotted_keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let dotted = thing_2;
            let [part_3, part_4] = unpack_rest(
                world,
                &world.call(&dotted, "split", Args::new([text(".")])).await?,
                0,
            )
            .await?;
            let parents = part_3;
            let leaf = part_4;
            let node = call(
                world,
                "hermes_cli.config:cfg_get",
                Args::new([cfg.clone()]).all(&parents, world).await?,
            )
            .await?;
            if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
                && (contains(world, &node, &leaf).await?)
            {
                remove_item(world, &node, &leaf).await?;
                world
                    .call(&stripped, "add", Args::new([dotted.clone()]))
                    .await?;
            }
        }
        Ok(Val::tuple([cfg.clone(), stripped.clone()]))
    })
}

/// `hermes_cli.config:_env_expand_match`
fn env_expand_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let raw = world.call(&m, "group", Args::new([Val::Int(0)])).await?;
        let inner = world
            .call(
                &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        let name = call(
            world,
            "hermes_cli.config:_env_ref_var_name",
            Args::new([inner.clone()]),
        )
        .await?;
        if name.is_none() {
            if !(world
                .is_true(
                    &world
                        .call(&inner, "startswith", Args::new([text("env:")]))
                        .await?,
                )
                .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:_is_non_env_secret_ref",
                            Args::new([inner.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                world.call(&world.look_up("hermes_cli.config:logger").await?, "warning", Args::new([text("Config ref %r uses source %r which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${env:NAME} instead"), raw.clone(), item(world, &world.call(&inner, "split", Args::new([text(":"), Val::Int(1)])).await?, &Val::Int(0)).await?])).await?;
            }
            return Ok(raw.clone());
        }
        let val = call(
            world,
            "hermes_cli.config:_env_ref_lookup",
            Args::new([name.clone()]),
        )
        .await?;
        if !val.is_none() {
            return Ok(val.clone());
        }
        if world
            .is_true(
                &world
                    .call(&inner, "startswith", Args::new([text("env:")]))
                    .await?,
            )
            .await?
        {
            world.call(&world.look_up("hermes_cli.config:logger").await?, "warning", Args::new([text("Config ref %r: %s is not set (check ~/.hermes/.env); keeping the literal placeholder"), raw.clone(), name.clone()])).await?;
        }
        Ok(raw.clone())
    })
}

/// `hermes_cli.config:_items_by_unique_name`
fn items_by_unique_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        if !(world
            .is_instance(&items, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let indexed = NewDict::default().done();
        let mut each_1 = Each::of(world, &items).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            if !(world
                .is_instance(&item_, &world.name("builtins:dict")?)
                .await?)
                || !(world
                    .is_instance(
                        &world.call(&item_, "get", Args::new([text("name")])).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            let name = item(world, &item_, &text("name")).await?;
            if contains(world, &indexed, &name).await? {
                return Ok(Val::None);
            }
            put_item(world, &indexed, &name, item_.clone()).await?;
        }
        Ok(indexed.clone())
    })
}

/// `hermes_cli.config:_preserve_env_ref_templates`
fn preserve_env_ref_templates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let raw = locals.take("raw");
        let loaded_expanded = locals.take("loaded_expanded");
        if world
            .is_instance(&current, &world.name("builtins:str")?)
            .await?
            && world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.config:_ENV_REF_RE").await?,
                            "search",
                            Args::new([raw.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            if (contains(
                world,
                &Val::tuple([raw.clone(), loaded_expanded.clone()]),
                &current,
            )
            .await?)
                || (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.config:_expand_env_vars",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                    &current,
                )
                .await?)
            {
                return Ok(raw.clone());
            }
            return Ok(current.clone());
        }
        if world
            .is_instance(&current, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&current, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let value = part_5;
                    new_1.put(
                        key.clone(),
                        call(
                            world,
                            "hermes_cli.config:_preserve_env_ref_templates",
                            Args::new([
                                value.clone(),
                                world.call(&raw, "get", Args::new([key.clone()])).await?,
                                if world
                                    .is_instance(&loaded_expanded, &world.name("builtins:dict")?)
                                    .await?
                                {
                                    world
                                        .call(&loaded_expanded, "get", Args::new([key.clone()]))
                                        .await?
                                } else {
                                    Val::None
                                },
                            ]),
                        )
                        .await?,
                    );
                }
                new_1.done()
            });
        }
        if world
            .is_instance(&current, &world.name("builtins:list")?)
            .await?
            && world
                .is_instance(&raw, &world.name("builtins:list")?)
                .await?
        {
            let current_by_name = call(
                world,
                "hermes_cli.config:_items_by_unique_name",
                Args::new([current.clone()]),
            )
            .await?;
            let raw_by_name = call(
                world,
                "hermes_cli.config:_items_by_unique_name",
                Args::new([raw.clone()]),
            )
            .await?;
            let loaded_by_name = call(
                world,
                "hermes_cli.config:_items_by_unique_name",
                Args::new([loaded_expanded.clone()]),
            )
            .await?;
            if !current_by_name.is_none() && !raw_by_name.is_none() {
                return Ok(list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &current).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let item_ = thing_8;
                        all_6.push(
                            call(
                                world,
                                "hermes_cli.config:_preserve_env_ref_templates",
                                Args::new([
                                    item_.clone(),
                                    world
                                        .call(
                                            &raw_by_name,
                                            "get",
                                            Args::new([world
                                                .call(&item_, "get", Args::new([text("name")]))
                                                .await?]),
                                        )
                                        .await?,
                                    if !loaded_by_name.is_none() {
                                        world
                                            .call(
                                                &loaded_by_name,
                                                "get",
                                                Args::new([world
                                                    .call(&item_, "get", Args::new([text("name")]))
                                                    .await?]),
                                            )
                                            .await?
                                    } else {
                                        Val::None
                                    },
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_6
                }));
            }
            return Ok(list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([current.clone()])).await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let index = part_12;
                    let item_ = part_13;
                    all_9.push(
                        call(
                            world,
                            "hermes_cli.config:_preserve_env_ref_templates",
                            Args::new([
                                item_.clone(),
                                if ordered(
                                    world,
                                    &index,
                                    &call(world, "builtins:len", Args::new([raw.clone()])).await?,
                                    std::cmp::Ordering::is_lt,
                                )
                                .await?
                                {
                                    item(world, &raw, &index).await?
                                } else {
                                    Val::None
                                },
                                if world
                                    .is_instance(&loaded_expanded, &world.name("builtins:list")?)
                                    .await?
                                    && (ordered(
                                        world,
                                        &index,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([loaded_expanded.clone()]),
                                        )
                                        .await?,
                                        std::cmp::Ordering::is_lt,
                                    )
                                    .await?)
                                {
                                    item(world, &loaded_expanded, &index).await?
                                } else {
                                    Val::None
                                },
                            ]),
                        )
                        .await?,
                    );
                }
                all_9
            }));
        }
        Ok(current.clone())
    })
}

/// `hermes_cli.config:_explicit_config_paths`
fn explicit_config_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let paths = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let walk = Shared::of(Val::None);
        walk.set(world.closure(
            "hermes_cli.config:_explicit_config_paths.<locals>._walk",
            &[],
            explicit_config_paths_walk,
            vec![
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
            ],
            &[("_walk", &walk), ("paths", &paths)],
        ));
        world
            .call(
                &walk.get(),
                "__call__",
                Args::new([config.clone(), Val::tuple([])]),
            )
            .await?;
        Ok(paths.get())
    })
}

/// `hermes_cli.config:_explicit_config_paths.<locals>._walk`
fn explicit_config_paths_walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let path = locals.take("path");
        let walk = locals.shared("_walk");
        let paths = locals.shared("paths");
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_1 =
                Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let child = part_4;
                world
                    .call(
                        &walk.get(),
                        "__call__",
                        Args::new([
                            child.clone(),
                            op(world, Op::Add, &path, &Val::tuple([key.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
        } else if world.is_true(&path).await?
            && !(world
                .is_instance(
                    &call(
                        world,
                        "hermes_cli.config:cfg_get",
                        Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?])
                            .all(&path, world)
                            .await?,
                    )
                    .await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
        {
            world
                .call(&paths.get(), "add", Args::new([path.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_strip_default_values`
fn strip_default_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let defaults = locals.take("defaults");
        let preserve_keys = locals.shared("preserve_keys");
        preserve_keys.set(
            op(
                world,
                Op::Or,
                &set(world, vec![Val::tuple([text("_config_version")])]).await?,
                &call(
                    world,
                    "builtins:set",
                    Args::new([{
                        let first_1 = preserve_keys.get();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?,
            )
            .await?,
        );
        let dropped = Shared::of(call(world, "builtins:object", Args::default()).await?);
        let strip = Shared::of(Val::None);
        strip.set(world.closure(
            "hermes_cli.config:_strip_default_values.<locals>._strip",
            &[],
            strip_default_values_strip,
            vec![
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "default",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("_strip", &strip),
                ("dropped", &dropped),
                ("preserve_keys", &preserve_keys),
            ],
        ));
        let stripped = world
            .call(
                &strip.get(),
                "__call__",
                Args::new([config.clone(), defaults.clone(), Val::tuple([])]),
            )
            .await?;
        Ok(if is_same(&stripped, &dropped.get()) {
            NewDict::default().done()
        } else {
            stripped.clone()
        })
    })
}

/// `hermes_cli.config:_strip_default_values.<locals>._strip`
fn strip_default_values_strip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let path = locals.take("path");
        let strip = locals.shared("_strip");
        let dropped = locals.shared("dropped");
        let preserve_keys = locals.shared("preserve_keys");
        if contains(world, &preserve_keys.get(), &path).await? {
            return call(world, "copy:deepcopy", Args::new([value.clone()])).await;
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
            && world.is_true(&value).await?
        {
            let default_dict = if world
                .is_instance(&default, &world.name("builtins:dict")?)
                .await?
            {
                default.clone()
            } else {
                NewDict::default().done()
            };
            let stripped = {
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    new_1.put(
                        k.clone(),
                        world
                            .call(
                                &strip.get(),
                                "__call__",
                                Args::new([
                                    v.clone(),
                                    world
                                        .call(&default_dict, "get", Args::new([k.clone()]))
                                        .await?,
                                    op(world, Op::Add, &path, &Val::tuple([k.clone()])).await?,
                                ]),
                            )
                            .await?,
                    );
                }
                new_1.done()
            };
            return Ok({
                let first_6 = {
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &world.call(&stripped, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let k = part_10;
                        let v = part_11;
                        if !(!is_same(&v, &dropped.get())) {
                            continue;
                        }
                        new_7.put(k.clone(), v.clone());
                    }
                    new_7.done()
                };
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    dropped.get()
                }
            });
        }
        Ok(if equal(world, &value, &default).await? {
            dropped.get()
        } else {
            call(world, "copy:deepcopy", Args::new([value.clone()])).await?
        })
    })
}

/// `hermes_cli.config:split_model_config_default`
fn split_model_config_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_default = locals.take("raw_default");
        if world
            .is_instance(&raw_default, &world.name("builtins:dict")?)
            .await?
        {
            let provider = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&raw_default, "get", Args::new([text("provider")]))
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
                .await?;
            let model = {
                let first_2 = world
                    .call(&raw_default, "get", Args::new([text("model")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world
                        .call(&raw_default, "get", Args::new([text("default")]))
                        .await?
                }
            };
            return Ok(Val::tuple([
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = model.clone();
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
                    .await?,
                provider.clone(),
            ]));
        }
        Ok(Val::tuple([
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = raw_default.clone();
                            if world.is_true(&first_4).await? {
                                first_4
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
            text(""),
        ]))
    })
}

/// `hermes_cli.config:require_writable_config`
fn require_writable_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        call(
            world,
            "hermes_cli.config:refuse_ignored_write",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:require_readable_config_before_write",
            Args::new([config_path.clone()]),
        )
        .await
    })
}

/// `hermes_cli.config:_write_config_state`
fn write_config_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        let data = locals.take("data");
        let allow_omissions = locals.take("allow_omissions");
        let extra_content_on_create = locals.take("extra_content_on_create");
        let create_only = locals.take("create_only");
        call(
            world,
            "hermes_cli.config:_refuse_failed_read",
            Args::new([config_path.get(), data.clone()]),
        )
        .await?;
        let create_config_if_absent = world
            .look_up("hermes_cli.config_backend:create_config_if_absent")
            .await?;
        let keeping_read_base = Shared::of(
            world
                .look_up("hermes_cli.config_backend:keeping_read_base")
                .await?,
        );
        call(
            world,
            "hermes_cli.config:refuse_redacted_config_credentials",
            Args::new([
                data.clone(),
                world.closure(
                    "hermes_cli.config:_write_config_state.<locals>.<lambda>",
                    &[],
                    write_config_state_lambda,
                    vec![],
                    &[
                        ("config_path", &config_path),
                        ("keeping_read_base", &keeping_read_base),
                    ],
                ),
            ]),
        )
        .await?;
        if world.is_true(&create_only).await? {
            if !extra_content_on_create.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "extra_content_on_create is not supported with create_only=True",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &create_config_if_absent,
                            "__call__",
                            Args::new([config_path.get(), data.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:FileExistsError",
                        Args::new([config_path.get()]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        if !world.is_true(&allow_omissions).await?
            || (world
                .is_instance(
                    &data,
                    &world.look_up("hermes_cli.config:EmptyConfigRead").await?,
                )
                .await?
                && world.is_true(&world.get(&data, "_empty").await?).await?)
        {
            let existing = world
                .call(
                    &keeping_read_base.get(),
                    "__call__",
                    Args::new([world.closure(
                        "hermes_cli.config:_write_config_state.<locals>.<lambda>",
                        &[],
                        write_config_state_lambda_2,
                        vec![],
                        &[("config_path", &config_path)],
                    )]),
                )
                .await?;
            call(
                world,
                "hermes_cli.config:_refuse_empty_read_overwrite",
                Args::new([
                    config_path.get(),
                    data.clone(),
                    existing.clone(),
                    data.clone(),
                ]),
            )
            .await?;
            let mut omitted = Val::None;
            if !world.is_true(&allow_omissions).await?
                && world
                    .is_true(&{
                        omitted = call(
                            world,
                            "hermes_cli.config:_omitted_config_paths",
                            Args::new([existing.clone(), data.clone()]),
                        )
                        .await?;
                        omitted.clone()
                    })
                    .await?
            {
                let shown_ = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([item(
                                world,
                                &omitted,
                                &slice(world, Val::None, Val::Int(12), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    &if ordered(
                        world,
                        &call(world, "builtins:len", Args::new([omitted.clone()])).await?,
                        &Val::Int(12),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str(", +");
                            shown_1 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:len", Args::new([omitted.clone()]))
                                        .await?,
                                    &Val::Int(12),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(" more");
                            Val::from(shown_1)
                        }
                    } else {
                        text("")
                    },
                )
                .await?;
                let exc = call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("omitted config paths: ");
                        shown_2 += &shown(world, &shown_, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
                return Err(raised_from(world, &call(world, "hermes_cli.config:_refuse_overwrite", Args::new([config_path.get(), text("would lose settings omitted by this write"), exc.clone(), text("Pass the complete current config, or use atomic_config_replace() only when deletion by omission is deliberate.")])).await?, &exc).await);
            }
        }
        call(
            world,
            "hermes_cli.config:write_config_document",
            Args::new([config_path.get(), data.clone()])
                .with("extra_content_on_create", extra_content_on_create.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:_mark_empty_read_saved",
            Args::new([data.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_write_config_state.<locals>.<lambda>`
fn write_config_state_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        let keeping_read_base = locals.shared("keeping_read_base");
        Ok(world
            .call(
                &keeping_read_base.get(),
                "__call__",
                Args::new([world.closure(
                    "hermes_cli.config:_write_config_state.<locals>.<lambda>.<locals>.<lambda>",
                    &[],
                    write_config_state_lambda_lambda,
                    vec![],
                    &[("config_path", &config_path)],
                )]),
            )
            .await?)
    })
}

/// `hermes_cli.config:_write_config_state.<locals>.<lambda>.<locals>.<lambda>`
fn write_config_state_lambda_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        Ok(call(
            world,
            "hermes_cli.config:read_user_config_raw",
            Args::new([config_path.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.config:_write_config_state.<locals>.<lambda>`
fn write_config_state_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        Ok(call(
            world,
            "hermes_cli.config:require_readable_config_before_write",
            Args::new([config_path.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.config:atomic_config_write`
fn atomic_config_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let data = locals.take("data");
        let extra_content_on_create = locals.take("extra_content_on_create");
        let create_only = locals.take("create_only");
        call(
            world,
            "hermes_cli.config:_write_config_state",
            Args::new([config_path.clone(), data.clone()])
                .with("allow_omissions", Val::Bool(false))
                .with("extra_content_on_create", extra_content_on_create.clone())
                .with("create_only", create_only.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:atomic_config_replace`
fn atomic_config_replace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let data = locals.take("data");
        let extra_content_on_create = locals.take("extra_content_on_create");
        call(
            world,
            "hermes_cli.config:_write_config_state",
            Args::new([config_path.clone(), data.clone()])
                .with("allow_omissions", Val::Bool(true))
                .with("extra_content_on_create", extra_content_on_create.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_ensure_dict`
fn ensure_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent = locals.take("parent");
        let key = locals.take("key");
        let mut child = world.call(&parent, "get", Args::new([key.clone()])).await?;
        if !(world
            .is_instance(&child, &world.name("builtins:dict")?)
            .await?)
        {
            child = NewDict::default().done();
            put_item(world, &parent, &key, child.clone()).await?;
        }
        Ok(child.clone())
    })
}

/// `hermes_cli.config:write_platform_config_field`
fn write_platform_config_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_key = locals.take("platform_key");
        let field_key = locals.take("field_key");
        let value = locals.take("value");
        let mut _raw = locals.take("raw");
        if world
            .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:managed_error",
                Args::new([text("save configuration")]),
            )
            .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .call(
                        &world.look_up("hermes_cli.config:ConfigStore").await?,
                        "active",
                        Args::default(),
                    )
                    .await?,
                "set_key",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("platforms.");
                        shown_1 += &shown(world, &platform_key, ' ', "").await?;
                        shown_1.push_str(".");
                        shown_1 += &shown(world, &field_key, ' ', "").await?;
                        Val::from(shown_1)
                    },
                    value.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_strip_managed_keys_for_save`
fn strip_managed_keys_for_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        let managed_keys = world
            .call(
                &world.look_up("hermes_cli.config:managed_scope").await?,
                "managed_config_keys",
                Args::default(),
            )
            .await?;
        if !world.is_true(&managed_keys).await? {
            return Ok(config.clone());
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:_strip_dotted_keys",
                Args::new([
                    call(world, "copy:deepcopy", Args::new([config.clone()])).await?,
                    managed_keys.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        config = part_1;
        let stripped = part_2;
        if world.is_true(&stripped).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("Note: ");
                    shown_3 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([stripped.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(
                        " managed setting(s) were not saved (managed by your administrator): ",
                    );
                    shown_3 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([stripped.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(config.clone())
    })
}

/// `hermes_cli.config:_commented_sections_for_save`
fn commented_sections_for_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let parts = list(vec![]);
        if world
            .call(
                &{
                    let first_2 = world
                        .call(&normalized, "get", Args::new([text("security")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("redact_secrets")]),
            )
            .await?
            .is_none()
        {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([world.look_up("hermes_cli.config:_SECURITY_COMMENT").await?]),
                )
                .await?;
        }
        let fb = world
            .call(
                &normalized,
                "get",
                Args::new([text("fallback_model"), NewDict::default().done()]),
            )
            .await?;
        let fb_entries = if world
            .is_instance(&fb, &world.name("builtins:list")?)
            .await?
        {
            fb.clone()
        } else {
            list(vec![fb.clone()])
        };
        if !({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &fb_entries).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let e = thing_6;
                if (world.is_instance(&e, &world.name("builtins:dict")?).await?
                    && world
                        .is_true(&world.call(&e, "get", Args::new([text("provider")])).await?)
                        .await?
                    && world
                        .is_true(&world.call(&e, "get", Args::new([text("model")])).await?)
                        .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }) {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([world.look_up("hermes_cli.config:_FALLBACK_COMMENT").await?]),
                )
                .await?;
        }
        Ok({
            let first_7 = world
                .call(&text(""), "join", Args::new([parts.clone()]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.config:save_config`
fn save_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        let strip_defaults = locals.take("strip_defaults");
        let preserve_keys = locals.take("preserve_keys");
        let merge_existing = locals.take("merge_existing");
        let mut raw_for_paths = Val::None;
        let mut current_normalized = Val::None;
        let scope_1 = world.look_up("hermes_cli.config:_CONFIG_LOCK").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.config:managed_error",
                    Args::new([text("save configuration")]),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(world, "hermes_cli.config:get_config_path", Args::default()).await?,
                    config.clone(),
                ]),
            )
            .await?;
            let config_path = Shared::of(part_3);
            let source_config = part_4;
            let file_lock = if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:supports_file_tooling",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.config:_path_write_lock",
                    Args::new([config_path.get(), text("config")]),
                )
                .await?
            } else {
                call(world, "hermes_cli.config:nullcontext", Args::default()).await?
            };
            let scope_5 = file_lock.clone();
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                call(
                    world,
                    "hermes_cli.config:_refuse_failed_read",
                    Args::new([config_path.get(), config.clone()]),
                )
                .await?;
                config = call(
                    world,
                    "hermes_cli.config:_strip_managed_keys_for_save",
                    Args::new([config.clone()]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.config:ensure_hermes_home",
                    Args::default(),
                )
                .await?;
                let keeping_read_base = world
                    .look_up("hermes_cli.config_backend:keeping_read_base")
                    .await?;
                raw_for_paths = world
                    .call(
                        &keeping_read_base,
                        "__call__",
                        Args::new([world.closure(
                            "hermes_cli.config:save_config.<locals>.<lambda>",
                            &[],
                            save_config_lambda,
                            vec![],
                            &[("config_path", &config_path)],
                        )]),
                    )
                    .await?;
                let rebase_for_save = world
                    .look_up("hermes_cli.config_worker_save:rebase_for_save")
                    .await?;
                config = world
                    .call(
                        &rebase_for_save,
                        "__call__",
                        Args::new([
                            config.clone(),
                            raw_for_paths.clone(),
                            merge_existing.clone(),
                        ]),
                    )
                    .await?;
                let value_7 = call(
                    world,
                    "hermes_cli.config:_canonicalize_config",
                    Args::new([config.clone()]),
                )
                .await?;
                let mut normalized = value_7.clone();
                current_normalized = value_7.clone();
                let canonical_raw = if world.is_true(&raw_for_paths).await? {
                    call(
                        world,
                        "hermes_cli.config:_canonicalize_config",
                        Args::new([raw_for_paths.clone()]),
                    )
                    .await?
                } else {
                    NewDict::default().done()
                };
                if world.is_true(&raw_for_paths).await? {
                    normalized = call(
                        world,
                        "hermes_cli.config:_preserve_env_ref_templates",
                        Args::new([
                            normalized.clone(),
                            canonical_raw.clone(),
                            world
                                .call(
                                    &world
                                        .look_up("hermes_cli.config:_LAST_EXPANDED_CONFIG_BY_PATH")
                                        .await?,
                                    "get",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([config_path.get()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                }
                if world.is_true(&strip_defaults).await? {
                    let effective_preserve_keys = op(
                        world,
                        Op::Or,
                        &call(
                            world,
                            "hermes_cli.config:_explicit_config_paths",
                            Args::new([raw_for_paths.clone()]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([{
                                let first_8 = preserve_keys.clone();
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    Val::tuple([])
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                    normalized = call(
                        world,
                        "hermes_cli.config:_strip_default_values",
                        Args::new([
                            normalized.clone(),
                            world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?,
                        ])
                        .with("preserve_keys", effective_preserve_keys.clone()),
                    )
                    .await?;
                }
                call(
                    world,
                    "hermes_cli.config:_refuse_empty_read_overwrite",
                    Args::new([
                        config_path.get(),
                        source_config.clone(),
                        canonical_raw.clone(),
                        normalized.clone(),
                    ]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.config:note_first_stamp",
                    Args::new([
                        world.get(&config_path.get(), "parent").await?,
                        raw_for_paths.clone(),
                        normalized.clone(),
                    ])
                    .with("preserve_keys", preserve_keys.clone()),
                )
                .await?;
                let backup_before_shrink = world
                    .look_up("hermes_cli.config_backups:backup_before_shrink")
                    .await?;
                world
                    .call(
                        &backup_before_shrink,
                        "__call__",
                        Args::new([config_path.get(), canonical_raw.clone(), normalized.clone()]),
                    )
                    .await?;
                normalized = world
                    .call(
                        &world.look_up("hermes_cli.config:EmptyConfigRead").await?,
                        "carry",
                        Args::new([source_config.clone(), normalized.clone()]),
                    )
                    .await?;
                call(
                    world,
                    "hermes_cli.config:atomic_config_replace",
                    Args::new([config_path.get(), normalized.clone()]).with(
                        "extra_content_on_create",
                        call(
                            world,
                            "hermes_cli.config:_commented_sections_for_save",
                            Args::new([normalized.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.config:_mark_empty_read_saved",
                    Args::new([source_config.clone()]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.config:_secure_file",
                    Args::new([config_path.get()]),
                )
                .await?;
                world
                    .call(
                        &world.look_up("hermes_cli.config:_RAW_CONFIG_CACHE").await?,
                        "pop",
                        Args::new([
                            call(world, "builtins:str", Args::new([config_path.get()])).await?,
                            Val::None,
                        ]),
                    )
                    .await?;
                let new_9 = call(
                    world,
                    "copy:deepcopy",
                    Args::new([current_normalized.clone()]),
                )
                .await?;
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.config:_LAST_EXPANDED_CONFIG_BY_PATH")
                        .await?,
                    &call(world, "builtins:str", Args::new([config_path.get()])).await?,
                    new_9,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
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
        let record_config_saved = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:record_config_saved")
            .await?;
        world
            .call(
                &record_config_saved,
                "__call__",
                Args::new([raw_for_paths.clone(), current_normalized.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:save_config.<locals>.<lambda>`
fn save_config_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        Ok(call(
            world,
            "hermes_cli.config:require_readable_config_before_write",
            Args::new([config_path.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.config:_parse_env_value`
fn parse_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_value = locals.take("raw_value");
        let parse = world.look_up("agent.secret_scope:_parse_env_value").await?;
        world
            .call(&parse, "__call__", Args::new([raw_value.clone()]))
            .await
    })
}

/// `hermes_cli.config:invalidate_env_cache`
fn invalidate_env_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.config:invalidate_env_file_cache",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:sanitize_env_file`
fn sanitize_env_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = call(world, "hermes_cli.config:get_env_path", Args::default()).await?;
        if !(world
            .is_true(&world.call(&env_path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut fixes = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.config:_env_write_lock",
            Args::new([env_path.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut original_lines = Val::None;
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([env_path.clone()])
                    .with("encoding", text("utf-8-sig"))
                    .with("errors", text("replace")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                original_lines = world.call(&f, "readlines", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let sanitized = call(
                world,
                "hermes_cli.config:_sanitize_env_lines",
                Args::new([original_lines.clone()]),
            )
            .await?;
            if equal(world, &sanitized, &original_lines).await? {
                return Ok(Flow::Return(Val::Int(0)));
            }
            fixes = {
                let first_11 = call(
                    world,
                    "builtins:abs",
                    Args::new([op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([sanitized.clone()])).await?,
                        &call(world, "builtins:len", Args::new([original_lines.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    call(
                        world,
                        "builtins:sum",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(
                                world,
                                &call(
                                    world,
                                    "builtins:zip",
                                    Args::new([original_lines.clone(), sanitized.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let [part_9, part_10] = unpack(world, &thing_8).await?;
                                let a = part_9;
                                let b = part_10;
                                if !(!equal(world, &a, &b).await?) {
                                    continue;
                                }
                                all_6.push(Val::Int(1));
                            }
                            all_6
                        })]),
                    )
                    .await?
                }
            };
            call(
                world,
                "hermes_cli.config:_write_env_lines",
                Args::new([env_path.clone(), sanitized.clone()])
                    .with("preserve_mode", Val::Bool(false)),
            )
            .await?;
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
            "hermes_cli.config:invalidate_env_cache",
            Args::default(),
        )
        .await?;
        Ok(fixes.clone())
    })
}

/// `hermes_cli.config:_read_env_lines`
fn read_env_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([env_path.clone()])
                .with("encoding", text("utf-8-sig"))
                .with("errors", text("replace")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let f = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.config:_sanitize_env_lines",
                    Args::new([world.call(&f, "readlines", Args::default()).await?]),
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

/// `hermes_cli.config:user_config_edit`
fn user_config_edit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:supports_file_tooling",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.config:require_readable_config_before_write",
                        Args::new([config_path.clone()]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        loop {
            let scope_1 = call(
                world,
                "hermes_cli.config:_path_write_lock",
                Args::new([config_path.clone(), text("config")]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.config:_CONFIG_LOCK").await?,
                                "acquire",
                                Args::default().with("blocking", Val::Bool(false)),
                            )
                            .await?,
                    )
                    .await?
                {
                    let done_3 = block(async {
                        locals
                            .give(
                                call(
                                    world,
                                    "hermes_cli.config:require_readable_config_before_write",
                                    Args::new([config_path.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    let end_4 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.config:_CONFIG_LOCK").await?,
                                "release",
                                Args::default(),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await?;
                    match end_4 {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    match done_3? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Ok(Flow::Return(Val::None));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            let scope_5 = world.look_up("hermes_cli.config:_CONFIG_LOCK").await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async { Ok(Flow::Next) }).await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
        }
    })
}

/// `hermes_cli.config:_env_write_lock`
fn env_write_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        let scope_1 = call(
            world,
            "hermes_cli.config:_path_write_lock",
            Args::new([env_path.clone(), text("environment")]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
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

/// `hermes_cli.config:_write_env_lines`
fn write_env_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        let lines = locals.take("lines");
        let preserve_mode = locals.take("preserve_mode");
        let newline = locals.take("newline");
        let mut original_mode = Val::None;
        let mut done_1 = block(async {
            original_mode = if world.is_true(&preserve_mode).await? {
                call(
                    world,
                    "stat:S_IMODE",
                    Args::new([world
                        .get(
                            &world.call(&env_path, "stat", Args::default()).await?,
                            "st_mode",
                        )
                        .await?]),
                )
                .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:mkstemp_beside",
                Args::new([env_path.clone()])
                    .with("suffix", text(".tmp"))
                    .with("prefix", text(".env_")),
            )
            .await?,
        )
        .await?;
        let fd = part_3;
        let tmp_path = part_4;
        let mut done_5 = block(async {
            let scope_6 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")])
                    .with("encoding", text("utf-8"))
                    .with("newline", newline.clone()),
            )
            .await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                let f = entered_8;
                world
                    .call(&f, "writelines", Args::new([lines.clone()]))
                    .await?;
                world.call(&f, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&f, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            call(
                world,
                "hermes_cli.config:atomic_replace",
                Args::new([tmp_path.clone(), env_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_5 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:BaseException")?).await? {
                done_5 = block(async {
                    let mut done_10 = block(async {
                        call(world, "os:unlink", Args::new([tmp_path.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_11) = &done_10 {
                        let error_11 = error_11.clone();
                        if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                            done_10 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_10? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_9.clone());
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !original_mode.is_none() {
            let mut done_12 = block(async {
                call(
                    world,
                    "os:chmod",
                    Args::new([env_path.clone(), original_mode.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
                    done_12 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            call(
                world,
                "hermes_cli.config:_secure_file",
                Args::new([env_path.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_quote_env_value`
fn quote_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if equal(world, &value, &text("")).await? {
            return Ok(value.clone());
        }
        if !((contains(world, &value, &text("#")).await?)
            || (contains(world, &value, &text("\"")).await?)
            || (contains(world, &value, &text("'")).await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &value).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let c = thing_4;
                    if (world
                        .is_true(&world.call(&c, "isspace", Args::default()).await?)
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(value.clone());
        }
        let escaped = world
            .call(
                &world
                    .call(&value, "replace", Args::new([text("\\"), text("\\\\")]))
                    .await?,
                "replace",
                Args::new([text("\""), text("\\\"")]),
            )
            .await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("\"");
            shown_5 += &shown(world, &escaped, ' ', "").await?;
            shown_5.push_str("\"");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.config:_env_line_defines_key`
fn env_line_defines_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let key = locals.take("key");
        let is_windows = locals.take("is_windows");
        let mut stripped = world.call(&line, "strip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&stripped, "startswith", Args::new([text("export ")]))
                    .await?,
            )
            .await?
        {
            stripped = world
                .call(
                    &item(
                        world,
                        &stripped,
                        &slice(world, Val::Int(7), Val::None, Val::None).await?,
                    )
                    .await?,
                    "lstrip",
                    Args::default(),
                )
                .await?;
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&stripped, "partition", Args::new([text("=")]))
                .await?,
        )
        .await?;
        let assigned_key = part_1;
        let separator = part_2;
        let _value = part_3;
        if !world.is_true(&separator).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_cli.config:_env_var_policy_name",
                    Args::new([world.call(&assigned_key, "strip", Args::default()).await?])
                        .with("is_windows", is_windows.clone()),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.config:_env_var_policy_name",
                    Args::new([key.clone()]).with("is_windows", is_windows.clone()),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.config:_publish_env_value`
fn publish_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let mut scope = Val::None;
        let mut routed = Val::None;
        let mut done_1 = block(async {
            let current_secret_scope = world
                .look_up("agent.secret_scope:current_secret_scope")
                .await?;
            let serves_routed_profile = world
                .look_up("agent.secret_scope:serves_routed_profile")
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&current_secret_scope, "__call__", Args::default())
                        .await?,
                    world
                        .call(&serves_routed_profile, "__call__", Args::default())
                        .await?,
                ]),
            )
            .await?;
            scope = part_2;
            routed = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let [part_5, part_6] =
                        unpack(world, &Val::tuple([Val::None, Val::Bool(false)])).await?;
                    scope = part_5;
                    routed = part_6;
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
        let targets = if world
            .is_instance(&scope, &world.name("builtins:dict")?)
            .await?
        {
            list(vec![scope.clone()])
        } else {
            list(vec![])
        };
        if !world.is_true(&routed).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:is_launch_only_env_key",
                        Args::new([key.clone()]),
                    )
                    .await?,
                )
                .await?)
            && (scope.is_none()
                || world
                    .is_instance(&scope, &world.name("builtins:dict")?)
                    .await?)
        {
            let disown_launch_value = world
                .look_up("hermes_cli.env_loader:disown_launch_value")
                .await?;
            world
                .call(&disown_launch_value, "__call__", Args::new([key.clone()]))
                .await?;
            world
                .call(
                    &targets,
                    "append",
                    Args::new([world.look_up("os:environ").await?]),
                )
                .await?;
        }
        let mut each_7 = Each::of(world, &targets).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let target = thing_8;
            if value.is_none() {
                world
                    .call(&target, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            } else {
                put_item(world, &target, &key, value.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:env_write_refusal`
fn env_write_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let action = locals.take("action");
        if world
            .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
            .await?
        {
            return call(
                world,
                "hermes_cli.config:format_managed_message",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &action, ' ', "").await?;
                    shown_1.push_str(" ");
                    shown_1 += &shown(world, &key, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await;
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.config:managed_scope").await?,
                        "is_env_managed",
                        Args::new([key.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Cannot ");
                shown_2 += &shown(world, &action, ' ', "").await?;
                shown_2.push_str(" ");
                shown_2 += &shown(world, &key, ' ', "").await?;
                shown_2.push_str(": it is managed by your administrator (");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.config:_managed_source",
                        Args::new([text(".env")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(") and cannot be changed.");
                Val::from(shown_2)
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_env_write_blocked`
fn env_write_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let action = locals.take("action");
        let refusal = call(
            world,
            "hermes_cli.config:env_write_refusal",
            Args::new([key.clone(), action.clone()]),
        )
        .await?;
        if world.is_true(&refusal).await? {
            call(
                world,
                "builtins:print",
                Args::new([refusal.clone()]).with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(Val::Bool(!refusal.is_none()))
    })
}

/// `hermes_cli.config:require_env_writable`
fn require_env_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let action = locals.take("action");
        let refusal = call(
            world,
            "hermes_cli.config:env_write_refusal",
            Args::new([key.clone(), action.clone()]),
        )
        .await?;
        if world.is_true(&refusal).await? {
            return Err(raised(
                world,
                &call(world, "builtins:ValueError", Args::new([refusal.clone()])).await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_managed_source`
fn managed_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let filename = locals.take("filename");
        let managed_dir = world
            .call(
                &world.look_up("hermes_cli.config:managed_scope").await?,
                "get_managed_dir",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&managed_dir).await? {
            op(world, Op::Div, &managed_dir, &filename).await?
        } else {
            text("the managed scope")
        })
    })
}

/// `hermes_cli.config:save_env_value`
fn save_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let mut value = locals.take("value");
        let mut env_path = locals.take("env_path");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_env_write_blocked",
                    Args::new([key.clone(), text("set")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config:validate_env_var_name_for_write",
            Args::new([key.clone()]),
        )
        .await?;
        value = call(
            world,
            "hermes_cli.config:normalize_env_value_for_write",
            Args::new([key.clone(), value.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:ensure_hermes_home",
            Args::default(),
        )
        .await?;
        env_path = if !env_path.is_none() {
            call(
                world,
                "hermes_cli.config:Path",
                Args::new([env_path.clone()]),
            )
            .await?
        } else {
            call(world, "hermes_cli.config:get_env_path", Args::default()).await?
        };
        let scope_1 = call(
            world,
            "hermes_cli.config:_env_write_lock",
            Args::new([env_path.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let lines = if world
                .is_true(&world.call(&env_path, "exists", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.config:_read_env_lines",
                    Args::new([env_path.clone()]),
                )
                .await?
            } else {
                list(vec![])
            };
            let serialized_value = call(
                world,
                "hermes_cli.config:_quote_env_value",
                Args::new([value.clone()]),
            )
            .await?;
            let idx = {
                let mut found_3 = None;
                let mut each_5 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([lines.clone()])).await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let i = part_7;
                    let line = part_8;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config:_env_line_defines_key",
                                Args::new([line.clone(), key.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    found_3 = Some(i.clone());
                    break 'search_4;
                }
                match found_3 {
                    Some(found_3) => found_3,
                    None => Val::None,
                }
            };
            if !idx.is_none() {
                put_item(world, &lines, &idx, {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(world, &key, ' ', "").await?;
                    shown_9.push_str("=");
                    shown_9 += &shown(world, &serialized_value, ' ', "").await?;
                    shown_9.push_str("\n");
                    Val::from(shown_9)
                })
                .await?;
            } else {
                if world.is_true(&lines).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &lines, &Val::Int(-1)).await?,
                                    "endswith",
                                    Args::new([text("\n")]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    let own_10 = lines.clone();
                    let index_11 = Val::Int(-1);
                    let new = change(
                        world,
                        Op::Add,
                        &item(world, &own_10, &index_11).await?,
                        &text("\n"),
                    )
                    .await?;
                    put_item(world, &own_10, &index_11, new).await?;
                }
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12 += &shown(world, &key, ' ', "").await?;
                            shown_12.push_str("=");
                            shown_12 += &shown(world, &serialized_value, ' ', "").await?;
                            shown_12.push_str("\n");
                            Val::from(shown_12)
                        }]),
                    )
                    .await?;
            }
            call(
                world,
                "hermes_cli.config:_write_env_lines",
                Args::new([env_path.clone(), lines.clone()]).with(
                    "preserve_mode",
                    world.call(&env_path, "exists", Args::default()).await?,
                ),
            )
            .await?;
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
            "hermes_cli.config:_publish_env_value",
            Args::new([key.clone(), value.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:invalidate_env_cache",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:custom_endpoint_key_env`
fn custom_endpoint_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let slug = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^A-Z0-9]+"),
                        text("_"),
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = identity.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "upper",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
                "strip",
                Args::new([text("_")]),
            )
            .await?;
        Ok(if world.is_true(&slug).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("HERMES_CUSTOM_");
                shown_2 += &shown(world, &slug, ' ', "").await?;
                shown_2.push_str("_API_KEY");
                Val::from(shown_2)
            }
        } else {
            text("HERMES_CUSTOM_API_KEY")
        })
    })
}

/// `hermes_cli.config:remove_env_value`
fn remove_env_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_env_write_blocked",
                    Args::new([key.clone(), text("remove")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.config:_ENV_VAR_NAME_RE").await?,
                        "match",
                        Args::new([key.clone()]),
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
                        let mut shown_1 = String::new();
                        shown_1.push_str("Invalid environment variable name: ");
                        shown_1 += &shown(world, &key, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let env_path = call(world, "hermes_cli.config:get_env_path", Args::default()).await?;
        if !(world
            .is_true(&world.call(&env_path, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.config:_publish_env_value",
                Args::new([key.clone(), Val::None]),
            )
            .await?;
            return Ok(Val::Bool(false));
        }
        let remove_whole_dotenv_assignments = world
            .look_up("hermes_cli.env_loader:remove_whole_dotenv_assignments")
            .await?;
        let mut found = Val::None;
        let scope_2 = call(
            world,
            "hermes_cli.config:_env_write_lock",
            Args::new([env_path.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            found = world
                .call(
                    &remove_whole_dotenv_assignments,
                    "__call__",
                    Args::new([
                        env_path.clone(),
                        key.clone(),
                        world.look_up("hermes_cli.config:_write_env_lines").await?,
                    ]),
                )
                .await?;
            if found.is_none() {
                let lines = call(
                    world,
                    "hermes_cli.config:_read_env_lines",
                    Args::new([env_path.clone()]),
                )
                .await?;
                let new_lines = list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &lines).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let line = thing_6;
                        if !(!(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.config:_env_line_defines_key",
                                    Args::new([line.clone(), key.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_4.push(line.clone());
                    }
                    all_4
                });
                found = Val::Bool(
                    ordered(
                        world,
                        &call(world, "builtins:len", Args::new([new_lines.clone()])).await?,
                        &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?,
                );
                if world.is_true(&found).await? {
                    call(
                        world,
                        "hermes_cli.config:_write_env_lines",
                        Args::new([env_path.clone(), new_lines.clone()])
                            .with("preserve_mode", Val::Bool(true)),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.config:_publish_env_value",
            Args::new([key.clone(), Val::None]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config:invalidate_env_cache",
            Args::default(),
        )
        .await?;
        Ok(found.clone())
    })
}

/// `hermes_cli.config:_write_anthropic_slots`
fn write_anthropic_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let api_key = locals.take("api_key");
        let save_fn = locals.take("save_fn");
        let token_first = locals.take("token_first");
        let writer = {
            let first_1 = save_fn.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.look_up("hermes_cli.config:save_env_value").await?
            }
        };
        let order = Val::tuple([
            Val::tuple([text("ANTHROPIC_TOKEN"), token.clone()]),
            Val::tuple([text("ANTHROPIC_API_KEY"), api_key.clone()]),
        ]);
        let mut each_2 = Each::of(
            world,
            &if world.is_true(&token_first).await? {
                order.clone()
            } else {
                call(world, "builtins:reversed", Args::new([order.clone()])).await?
            },
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let name = part_4;
            let value = part_5;
            world
                .call(
                    &writer,
                    "__call__",
                    Args::new([name.clone(), value.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:save_anthropic_oauth_token`
fn save_anthropic_oauth_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let save_fn = locals.take("save_fn");
        call(
            world,
            "hermes_cli.config:_write_anthropic_slots",
            Args::new([value.clone(), text(""), save_fn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:use_anthropic_claude_code_credentials`
fn use_anthropic_claude_code_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let save_fn = locals.take("save_fn");
        call(
            world,
            "hermes_cli.config:_write_anthropic_slots",
            Args::new([text(""), text(""), save_fn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:save_anthropic_api_key`
fn save_anthropic_api_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let save_fn = locals.take("save_fn");
        call(
            world,
            "hermes_cli.config:_write_anthropic_slots",
            Args::new([text(""), value.clone(), save_fn.clone()])
                .with("token_first", Val::Bool(false)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:save_env_value_secure`
fn save_env_value_secure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let save_provider_env_credential = world
            .look_up("hermes_cli.credential_lifecycle:save_provider_env_credential")
            .await?;
        world
            .call(
                &save_provider_env_credential,
                "__call__",
                Args::new([key.clone(), value.clone()]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("success"), Val::Bool(true));
            new_1.put(text("stored_as"), key.clone());
            new_1.put(text("validated"), Val::Bool(false));
            new_1.done()
        })
    })
}

/// `hermes_cli.config:reload_env`
fn reload_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let loaded_plugin_env = world
            .look_up("hermes_cli.config_env_routing:loaded_plugin_env")
            .await?;
        let reapply_terminal_config_bridge = world
            .look_up("hermes_cli.env_loader:_reapply_terminal_config_bridge")
            .await?;
        let disown_launch_value = world
            .look_up("hermes_cli.env_loader:disown_launch_value")
            .await?;
        let dotenv_unreadable = world
            .look_up("hermes_cli.env_loader:dotenv_unreadable")
            .await?;
        let launch_supplied = world
            .look_up("hermes_cli.env_loader:launch_supplied")
            .await?;
        let publish_env_changes = world
            .look_up("hermes_cli.env_loader:publish_env_changes")
            .await?;
        let [part_6, part_7] = unpack(
            world,
            &Val::tuple([
                {
                    let new_1 = NewDict::default();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &call(world, "hermes_cli.config:load_env", Args::default()).await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let key_2 = part_4;
                        let value = part_5;
                        new_1.put(
                            call(
                                world,
                                "hermes_cli.config:process_env_key",
                                Args::new([key_2.clone()]),
                            )
                            .await?,
                            value.clone(),
                        );
                    }
                    new_1.done()
                },
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.look_up("os:environ").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let env_vars = part_6;
        let before = part_7;
        let known = if world
            .is_true(
                &world
                    .call(
                        &dotenv_unreadable,
                        "__call__",
                        Args::new([
                            call(world, "hermes_cli.config:get_env_path", Args::default()).await?,
                        ]),
                    )
                    .await?,
            )
            .await?
        {
            call(world, "builtins:set", Args::default()).await?
        } else {
            op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?]),
                    )
                    .await?,
                    &world.look_up("hermes_cli.config:_EXTRA_ENV_KEYS").await?,
                )
                .await?,
                &world
                    .call(&loaded_plugin_env, "__call__", Args::default())
                    .await?,
            )
            .await?
        };
        let dropped = set(world, {
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([
                                world.look_up("hermes_cli.config:process_env_key").await?,
                                known.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                    &world.call(&env_vars, "keys", Args::default()).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let key_2 = thing_10;
                if !((contains(world, &before, &key_2).await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config:is_launch_only_env_key",
                                Args::new([key_2.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(&launch_supplied, "__call__", Args::new([key_2.clone()]))
                                .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_8.push(key_2.clone());
            }
            all_8
        })
        .await?;
        let staged = {
            let new_11 = NewDict::default();
            let mut each_12 =
                Each::of(world, &world.call(&before, "items", Args::default()).await?).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                let key_2 = part_14;
                let value = part_15;
                if !(!contains(world, &dropped, &key_2).await?) {
                    continue;
                }
                new_11.put(key_2.clone(), value.clone());
            }
            new_11.done()
        };
        let mut each_16 = Each::of(
            world,
            &world
                .iterator(&list({
                    let mut all_18 = Vec::new();
                    let mut each_19 = Each::of(world, &env_vars).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let k = thing_20;
                        if !(!(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.config:is_launch_only_env_key",
                                    Args::new([k.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_18.push(k.clone());
                    }
                    all_18
                }))
                .await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let key = thing_17;
            world
                .call(&disown_launch_value, "__call__", Args::new([key.clone()]))
                .await?;
            put_item(world, &staged, &key, item(world, &env_vars, &key).await?).await?;
        }
        world
            .call(
                &reapply_terminal_config_bridge,
                "__call__",
                Args::new([
                    call(world, "hermes_cli.config:get_hermes_home", Args::default()).await?,
                ])
                .with("env", staged.clone()),
            )
            .await?;
        world
            .call(
                &publish_env_changes,
                "__call__",
                Args::new([
                    before.clone(),
                    staged.clone(),
                    call(world, "builtins:set", Args::new([env_vars.clone()])).await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.config:get_env_value_prefer_dotenv`
fn get_env_value_prefer_dotenv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let current_profile_secret_snapshot = world
            .look_up("hermes_cli.secret_snapshot:current_profile_secret_snapshot")
            .await?;
        let prefer_profile_value = world
            .look_up("hermes_cli.secret_snapshot:prefer_profile_value")
            .await?;
        call(world, "hermes_cli.config:load_env", Args::default()).await?;
        world
            .call(
                &prefer_profile_value,
                "__call__",
                Args::new([
                    key.clone(),
                    world
                        .get(
                            &world
                                .call(
                                    &current_profile_secret_snapshot,
                                    "__call__",
                                    Args::default(),
                                )
                                .await?,
                            "values",
                        )
                        .await?,
                    world
                        .look_up("hermes_cli.config:_scoped_environ_get")
                        .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.config:redact_key`
fn redact_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let mask_secret = world.look_up("agent.redact:mask_secret").await?;
        world
            .call(
                &mask_secret,
                "__call__",
                Args::new([key.clone()]).with(
                    "empty",
                    call(
                        world,
                        "hermes_cli.config:color",
                        Args::new([
                            text("(not set)"),
                            world
                                .get(&world.look_up("hermes_cli.config:Colors").await?, "DIM")
                                .await?,
                        ]),
                    )
                    .await?,
                ),
            )
            .await
    })
}

/// `hermes_cli.config:edit_config`
fn edit_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:managed_error",
                Args::new([text("edit configuration")]),
            )
            .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:supports_file_tooling",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            call(world, "hermes_cli.config:_exit_invalid", Args::new([text("`hermes config edit` opens the local config file, and this config backend has none. Use `hermes config set <key> <value>` instead.")])).await?;
        }
        let config_path = call(world, "hermes_cli.config:get_config_path", Args::default()).await?;
        if !(world
            .is_true(&world.call(&config_path, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.config:seed_config_file",
                Args::new([config_path.clone()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Created ");
                    shown_1 += &shown(world, &config_path, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        }
        let candidates =
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                list(vec![
                    text("notepad"),
                    text("code"),
                    text("vim"),
                    text("vi"),
                    text("nano"),
                ])
            } else {
                list(vec![
                    text("nano"),
                    text("vim"),
                    text("vi"),
                    text("code"),
                    text("notepad"),
                ])
            };
        let editor = {
            let first_7 = call(world, "os:getenv", Args::new([text("EDITOR")])).await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = call(world, "os:getenv", Args::new([text("VISUAL")])).await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let mut found_2 = None;
                            let mut each_4 = Each::of(world, &candidates).await?;
                            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                                let cmd = thing_5;
                                if !(world
                                    .is_true(
                                        &call(world, "shutil:which", Args::new([cmd.clone()]))
                                            .await?,
                                    )
                                    .await?)
                                {
                                    continue;
                                }
                                found_2 = Some(cmd.clone());
                                break 'search_3;
                            }
                            match found_2 {
                                Some(found_2) => found_2,
                                None => Val::None,
                            }
                        }
                    }
                }
            }
        };
        if !world.is_true(&editor).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No editor found. Config file is at:")]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("  ");
                    shown_8 += &shown(world, &config_path, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("Opening ");
                shown_9 += &shown(world, &config_path, ' ', "").await?;
                shown_9.push_str(" in ");
                shown_9 += &shown(world, &editor, ' ', "").await?;
                shown_9.push_str("...");
                Val::from(shown_9)
            }]),
        )
        .await?;
        call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                editor.clone(),
                call(world, "builtins:str", Args::new([config_path.clone()])).await?,
            ])])
            .with("check", Val::Bool(false)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_default_value_for_key`
fn default_value_for_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dotted_key = locals.take("dotted_key");
        let node = call(
            world,
            "hermes_cli.config:cfg_get",
            Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?])
                .all(
                    &call(
                        world,
                        "hermes_cli.config:_split_key_path",
                        Args::new([dotted_key.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?,
        )
        .await?;
        Ok(
            if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
            {
                Val::None
            } else {
                node.clone()
            },
        )
    })
}

/// `hermes_cli.config:_known_top_level_keys`
fn known_top_level_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.config:_EXTRA_KNOWN_ROOT_KEYS")
                    .await?,
            )
            .await?,
            &world
                .look_up("hermes_cli.config:_OPEN_SUBKEY_TOP_LEVEL_KEYS")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.config:_suggest_closest_key`
fn suggest_closest_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let candidates = locals.take("candidates");
        let cutoff = locals.take("cutoff");
        call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "builtins:iter",
                    Args::new([call(
                        world,
                        "difflib:get_close_matches",
                        Args::new([
                            key.clone(),
                            call(world, "builtins:sorted", Args::new([candidates.clone()])).await?,
                        ])
                        .with("n", Val::Int(1))
                        .with("cutoff", cutoff.clone()),
                    )
                    .await?]),
                )
                .await?,
                Val::None,
            ]),
        )
        .await
    })
}

/// `hermes_cli.config:_validate_config_key`
fn validate_config_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:_validate_schema_key",
                Args::new([key.clone()]),
            )
            .await?,
        )
        .await?;
        let known = part_1;
        let suggestion = part_2;
        if world.is_true(&known).await? || !world.is_true(&key).await? {
            return Ok(Val::tuple([known.clone(), suggestion.clone()]));
        }
        let is_runtime_read_key = world
            .look_up("hermes_cli.config_runtime_keys:is_runtime_read_key")
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &is_runtime_read_key,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.config:_split_key_path",
                                Args::new([key.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?
            {
                Val::tuple([Val::Bool(true), Val::None])
            } else {
                Val::tuple([Val::Bool(false), suggestion.clone()])
            },
        )
    })
}

/// `hermes_cli.config:_validate_schema_key`
fn validate_schema_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        if !world.is_true(&key).await? {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let segments = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([key.clone()]),
        )
        .await?;
        let top = item(world, &segments, &Val::Int(0)).await?;
        let left_core_terminal_keys = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE_TERMINAL_KEYS")
            .await?;
        if world
            .is_true(
                &world
                    .call(&top, "startswith", Args::new([text("_")]))
                    .await?,
            )
            .await?
            || (contains(
                world,
                &world
                    .look_up("hermes_cli.config:_PLATFORM_CONTAINER_KEYS")
                    .await?,
                &top,
            )
            .await?)
            || (contains(world, &left_core_terminal_keys, &key).await?)
        {
            return Ok(Val::tuple([Val::Bool(true), Val::None]));
        }
        let known = call(
            world,
            "hermes_cli.config:_known_top_level_keys",
            Args::default(),
        )
        .await?;
        let mut rest = Val::None;
        if !contains(world, &known, &top).await? {
            let suggestion = call(
                world,
                "hermes_cli.config:_suggest_closest_key",
                Args::new([top.clone(), known.clone()]),
            )
            .await?;
            if suggestion.is_none() {
                return Ok(Val::tuple([Val::Bool(false), Val::None]));
            }
            rest = world
                .call(
                    &text("."),
                    "join",
                    Args::new([item(
                        world,
                        &segments,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            return Ok(Val::tuple([
                Val::Bool(false),
                if world.is_true(&rest).await? {
                    {
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &suggestion, ' ', "").await?;
                        shown_1.push_str(".");
                        shown_1 += &shown(world, &rest, ' ', "").await?;
                        Val::from(shown_1)
                    }
                } else {
                    suggestion.clone()
                },
            ]));
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.config:_OPEN_SUBKEY_TOP_LEVEL_KEYS")
                .await?,
            &top,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(true), Val::None]));
        }
        let mut node = world
            .call(
                &world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?,
                "get",
                Args::new([top.clone()]),
            )
            .await?;
        let consumed = list(vec![top.clone()]);
        let mut sibling = Val::None;
        let mut each_2 = Each::of(
            world,
            &item(
                world,
                &segments,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let seg = thing_3;
            if (contains(
                world,
                &world
                    .look_up("hermes_cli.config:_PLATFORM_CONTAINER_KEYS")
                    .await?,
                &seg,
            )
            .await?)
                || !(world
                    .is_instance(&node, &world.name("builtins:dict")?)
                    .await?)
                || !world.is_true(&node).await?
            {
                return Ok(Val::tuple([Val::Bool(true), Val::None]));
            }
            if !contains(world, &node, &seg).await? {
                rest = world
                    .call(
                        &text("."),
                        "join",
                        Args::new([item(
                            world,
                            &segments,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([consumed.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                if (contains(
                    world,
                    &op(
                        world,
                        Op::Or,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?]),
                        )
                        .await?,
                        &world
                            .look_up("hermes_cli.config:_OPEN_SUBKEY_TOP_LEVEL_KEYS")
                            .await?,
                    )
                    .await?,
                    &item(
                        world,
                        &call(
                            world,
                            "hermes_cli.config:_split_key_path",
                            Args::new([rest.clone()]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?)
                    && world
                        .is_true(
                            &item(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.config:_validate_config_key",
                                    Args::new([rest.clone()]),
                                )
                                .await?,
                                &Val::Int(0),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Ok(Val::tuple([Val::Bool(false), rest.clone()]));
                }
                sibling = call(
                    world,
                    "hermes_cli.config:_suggest_closest_key",
                    Args::new([
                        seg.clone(),
                        call(
                            world,
                            "builtins:set",
                            Args::new([world.call(&node, "keys", Args::default()).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                if !sibling.is_none() {
                    return Ok(Val::tuple([
                        Val::Bool(false),
                        world
                            .call(
                                &text("."),
                                "join",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &consumed,
                                    &list(vec![sibling.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                    ]));
                }
                return Ok(Val::tuple([Val::Bool(false), Val::None]));
            }
            world
                .call(&consumed, "append", Args::new([seg.clone()]))
                .await?;
            node = item(world, &node, &seg).await?;
        }
        Ok(Val::tuple([Val::Bool(true), Val::None]))
    })
}

/// `hermes_cli.config:_is_wrong_prefix_suggestion`
fn is_wrong_prefix_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let suggestion = locals.take("suggestion");
        if !world.is_true(&suggestion).await? {
            return Ok(Val::Bool(false));
        }
        let key_segments = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([key.clone()]),
        )
        .await?;
        let suggestion_segments = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([suggestion.clone()]),
        )
        .await?;
        Ok({
            let first_2 = Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([suggestion_segments.clone()]),
                    )
                    .await?,
                    &call(world, "builtins:len", Args::new([key_segments.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        equal(
                            world,
                            &item(
                                world,
                                &key_segments,
                                &slice(
                                    world,
                                    negative(
                                        world,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([suggestion_segments.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            &suggestion_segments,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        item(
                            world,
                            &call(
                                world,
                                "hermes_cli.config:_validate_config_key",
                                Args::new([suggestion.clone()]),
                            )
                            .await?,
                            &Val::Int(0),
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

/// `hermes_cli.config:_looks_structured_value`
fn looks_structured_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let stripped = world.call(&value, "lstrip", Args::default()).await?;
        if contains(
            world,
            &Val::tuple([text("["), text("{")]),
            &item(
                world,
                &stripped,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if !contains(world, &value, &text("\n")).await? {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(
            world,
            &world.call(&value, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let item_ = world.call(&line, "strip", Args::default()).await?;
            if (equal(world, &item_, &text("-")).await?)
                || world
                    .is_true(
                        &world
                            .call(&item_, "startswith", Args::new([text("- ")]))
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&item_, "partition", Args::new([text(": ")]))
                    .await?,
            )
            .await?;
            let head = part_3;
            let sep = part_4;
            let _rest = part_5;
            if world.is_true(&sep).await?
                && world.is_true(&head).await?
                && (!contains(world, &head, &text(" ")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(&head, "startswith", Args::new([text("#")]))
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::Bool(true));
            }
            if world
                .is_true(
                    &world
                        .call(&item_, "endswith", Args::new([text(":")]))
                        .await?,
                )
                .await?
                && (!contains(
                    world,
                    &item(
                        world,
                        &item_,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?,
                    &text(" "),
                )
                .await?)
                && world
                    .is_true(
                        &item(
                            world,
                            &item_,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.config:_coerce_config_set_value`
fn coerce_config_set_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        if world
            .is_instance(
                &call(
                    world,
                    "hermes_cli.config:_default_value_for_key",
                    Args::new([key.clone()]),
                )
                .await?,
                &world.name("builtins:str")?,
            )
            .await?
            && (call(
                world,
                "hermes_cli.config:_legacy_boolean_word",
                Args::new([key.clone(), value.clone()]),
            )
            .await?
            .is_none())
            && !((equal(world, &key, &text("model")).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:_looks_structured_value",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return Ok(value.clone());
        }
        let stripped = world.call(&value, "strip", Args::default()).await?;
        let lower = world.call(&stripped, "lower", Args::default()).await?;
        if contains(
            world,
            &world.look_up("hermes_cli.config:_SCALAR_WORDS").await?,
            &lower,
        )
        .await?
        {
            return item(
                world,
                &world.look_up("hermes_cli.config:_SCALAR_WORDS").await?,
                &lower,
            )
            .await;
        }
        let quoted = if world
            .is_instance(
                &call(
                    world,
                    "hermes_cli.config:_default_value_for_key",
                    Args::new([key.clone()]),
                )
                .await?,
                &world.name("builtins:bool")?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.config:_quoted_bool",
                Args::new([stripped.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !quoted.is_none() {
            return Ok(quoted.clone());
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world.look_up("hermes_cli.config:_coerce_int").await?,
                world.look_up("hermes_cli.config:_coerce_float").await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let coerce = thing_2;
            let coerced = world
                .call(&coerce, "__call__", Args::new([stripped.clone()]))
                .await?;
            if !coerced.is_none() {
                return Ok(coerced.clone());
            }
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_looks_structured_value",
                    Args::new([value.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(value.clone());
        }
        let mut parsed = Val::None;
        let mut done_3 = block(async {
            parsed = world
                .call(
                    &world.look_up("hermes_cli.config:yaml").await?,
                    "safe_load",
                    Args::new([value.clone()]),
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
                &world
                    .get(&world.look_up("hermes_cli.config:yaml").await?, "YAMLError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
let detail = item(world, &world.call(&call(world, "builtins:str", Args::new([{ let first_5 = call(world, "builtins:getattr", Args::new([exc.clone(), text("problem"), Val::None])).await?;
if world.is_true(&first_5).await? { first_5 } else { exc.clone() } }])).await?, "splitlines", Args::default()).await?, &Val::Int(0)).await?;
call(world, "hermes_cli.config:_exit_invalid", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("✗ Value for '");
shown_6 += &shown(world, &key, ' ', "").await?;
shown_6.push_str("' looks like a list/mapping but is not valid YAML/JSON (");
shown_6 += &shown(world, &detail, ' ', "").await?;
shown_6.push_str(") — nothing was written.\n  Fix the literal, or quote it (e.g. \"'[text'\") to store a plain string.");
Val::from(shown_6) }])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(
                &parsed,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:dict")?]),
            )
            .await?
        {
            return Ok(parsed.clone());
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.config:_expected_container_type`
fn expected_container_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let user_config = locals.take("user_config");
        let parts = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([key.clone()]),
        )
        .await?;
        let mut schema_node = call(
            world,
            "hermes_cli.config:cfg_get",
            Args::new([world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?])
                .all(&parts, world)
                .await?,
        )
        .await?;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && world
                .is_instance(&schema_node, &world.name("builtins:dict")?)
                .await?
        {
            schema_node = Val::None;
        }
        let existing = call(
            world,
            "hermes_cli.config:_get_nested",
            Args::new([user_config.clone(), key.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                schema_node.clone(),
                world
                    .call(
                        &world
                            .look_up("hermes_cli.config:_KNOWN_CONTAINER_TYPES")
                            .await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?,
                existing.clone(),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let node = thing_2;
            if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
                || (equal(world, &node, &text("mapping")).await?)
            {
                return Ok(text("mapping"));
            }
            if world
                .is_instance(&node, &world.name("builtins:list")?)
                .await?
                || (equal(world, &node, &text("list")).await?)
            {
                return Ok(text("list"));
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_refuse_container_type_mismatch`
fn refuse_container_type_mismatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let user_config = locals.take("user_config");
        let force = locals.take("force");
        let expected = call(
            world,
            "hermes_cli.config:_expected_container_type",
            Args::new([key.clone(), user_config.clone()]),
        )
        .await?;
        if expected.is_none() {
            return Ok(value.clone());
        }
        if (equal(world, &expected, &text("list")).await?)
            && world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            && (contains(
                world,
                &world
                    .look_up("hermes_cli.config:_SCALAR_AS_ONE_ITEM_LIST_KEYS")
                    .await?,
                &key,
            )
            .await?)
        {
            return Ok(list(vec![value.clone()]));
        }
        let ok_ = if equal(world, &expected, &text("list")).await? {
            Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:list")?)
                    .await?,
            )
        } else {
            Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?,
            )
        };
        if world.is_true(&ok_).await?
            || ((equal(world, &expected, &text("mapping")).await?) && world.is_true(&force).await?)
        {
            return Ok(value.clone());
        }
        let got = if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            world
                .get(
                    &call(world, "builtins:type", Args::new([value.clone()])).await?,
                    "__name__",
                )
                .await?
        } else {
            text("string")
        };
        let literal = if equal(world, &expected, &text("list")).await? {
            text("[item, ...]")
        } else {
            text("{key: value}")
        };
        call(world, "hermes_cli.config:_exit_invalid", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("✗ Cannot set '");
shown_1 += &shown(world, &key, ' ', "").await?;
shown_1.push_str("': it must be a ");
shown_1 += &shown(world, &expected, ' ', "").await?;
shown_1.push_str(", got a ");
shown_1 += &shown(world, &got, ' ', "").await?;
shown_1.push_str(" — nothing was written.\n  Pass a YAML/JSON literal, e.g.:\n    hermes config set ");
shown_1 += &shown(world, &key, ' ', "").await?;
shown_1.push_str(" '");
shown_1 += &shown(world, &literal, ' ', "").await?;
shown_1.push_str("'\n  or edit config.yaml directly.");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_redirect_platform_display_key`
fn redirect_platform_display_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut key = locals.take("key");
        let mut segs = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([key.clone()]),
        )
        .await?;
        let mut note = Val::None;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([segs.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &segs, &Val::Int(0)).await?,
                &text("gateway"),
            )
            .await?)
            && (equal(
                world,
                &item(world, &segs, &Val::Int(1)).await?,
                &text("platforms"),
            )
            .await?)
        {
            segs = item(
                world,
                &segs,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
            key = world
                .call(&text("."), "join", Args::new([segs.clone()]))
                .await?;
            note = {
                let mut shown_1 = String::new();
                shown_1.push_str("  (note: the top-level platforms.");
                shown_1 += &shown(world, &item(world, &segs, &Val::Int(1)).await?, ' ', "").await?;
                shown_1.push_str(" block outranks gateway.platforms — saved as ");
                shown_1 += &shown(world, &key, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            };
        }
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([segs.clone()])).await?,
            &Val::Int(3),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &segs, &Val::Int(0)).await?,
                &text("platforms"),
            )
            .await?)
        {
            return Ok(Val::tuple([key.clone(), note.clone()]));
        }
        let mut display_keys = Val::None;
        let mut done_2 = block(async {
            display_keys = world
                .look_up("gateway.display_config:OVERRIDEABLE_KEYS")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::tuple([key.clone(), note.clone()])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !contains(
            world,
            &display_keys,
            &item(world, &segs, &Val::Int(2)).await?,
        )
        .await?
        {
            return Ok(Val::tuple([key.clone(), note.clone()]));
        }
        let canonical = {
            let mut shown_4 = String::new();
            shown_4.push_str("display.platforms.");
            shown_4 += &shown(world, &item(world, &segs, &Val::Int(1)).await?, ' ', "").await?;
            shown_4.push_str(".");
            shown_4 += &shown(world, &item(world, &segs, &Val::Int(2)).await?, ' ', "").await?;
            Val::from(shown_4)
        };
        Ok(Val::tuple([canonical.clone(), {
            let mut shown_5 = String::new();
            shown_5.push_str("  (note: per-platform display setting — saved as ");
            shown_5 += &shown(world, &canonical, ' ', "").await?;
            shown_5.push_str(")");
            Val::from(shown_5)
        }]))
    })
}

/// `hermes_cli.config:_legacy_gateway_platforms_key`
fn legacy_gateway_platforms_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let requested_key = locals.take("requested_key");
        let segs = call(
            world,
            "hermes_cli.config:_split_key_path",
            Args::new([requested_key.clone()]),
        )
        .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([segs.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &segs, &Val::Int(0)).await?,
                &text("gateway"),
            )
            .await?)
            && (equal(
                world,
                &item(world, &segs, &Val::Int(1)).await?,
                &text("platforms"),
            )
            .await?)
        {
            return world
                .call(&text("."), "join", Args::new([segs.clone()]))
                .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_exit_if_key_managed`
fn exit_if_key_managed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let action = locals.take("action");
        let configlockederror = world
            .look_up("hermes_cli.config_backend:ConfigLockedError")
            .await?;
        let check_key_write_locks = world
            .look_up("hermes_cli.config_store:check_key_write_locks")
            .await?;
        let mut done_1 = block(async {
            if equal(world, &action, &text("unset")).await? {
                world
                    .call(
                        &check_key_write_locks,
                        "__call__",
                        Args::new([world
                            .get(
                                &call(world, "hermes_cli.config:get_config_path", Args::default())
                                    .await?,
                                "parent",
                            )
                            .await?])
                        .with("unsets", Val::tuple([key.clone()])),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &check_key_write_locks,
                        "__call__",
                        Args::new([world
                            .get(
                                &call(world, "hermes_cli.config:get_config_path", Args::default())
                                    .await?,
                                "parent",
                            )
                            .await?])
                        .with("sets", Val::tuple([key.clone()])),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &configlockederror).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(world, "builtins:str", Args::new([exc.clone()])).await?])
                            .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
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

/// `hermes_cli.config:_touch_skin_file`
fn touch_skin_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        if (equal(world, &key, &text("display.skin")).await?)
            && world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            && world.is_true(&value).await?
        {
            let mut done_1 = block(async {
                let skin_file = op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &call(world, "hermes_cli.config:get_hermes_home", Args::default()).await?,
                        &text("skins"),
                    )
                    .await?,
                    &{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &value, ' ', "").await?;
                        shown_2.push_str(".yaml");
                        Val::from(shown_2)
                    },
                )
                .await?;
                if world
                    .is_true(&world.call(&skin_file, "exists", Args::default()).await?)
                    .await?
                {
                    world.call(&skin_file, "touch", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_exit_invalid`
fn exit_invalid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "builtins:print",
            Args::new([msg.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_write_user_config`
fn write_user_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let user_config = locals.take("user_config");
        call(
            world,
            "hermes_cli.config:ensure_hermes_home",
            Args::default(),
        )
        .await?;
        let recording_raw_config_write = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:recording_raw_config_write")
            .await?;
        world
            .call(
                &recording_raw_config_write,
                "__call__",
                Args::new([
                    config_path.clone(),
                    user_config.clone(),
                    world
                        .look_up("hermes_cli.config:atomic_config_replace")
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_print_unknown_key_notice`
fn print_unknown_key_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let suggestion = locals.take("suggestion");
        call(world, "builtins:print", Args::new([call(world, "hermes_cli.config:color", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("⚠ '");
shown_1 += &shown(world, &key, ' ', "").await?;
shown_1.push_str("' is not a recognized config key — it was saved anyway, but Hermes may not read it.");
Val::from(shown_1) }, world.get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW").await?])).await?])).await?;
        if world.is_true(&suggestion).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("  Did you mean: ");
                            shown_2 += &shown(world, &suggestion, ' ', "").await?;
                            Val::from(shown_2)
                        },
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([call(
                    world,
                    "hermes_cli.config:_split_key_path",
                    Args::new([key.clone()]),
                )
                .await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?
        {
            call(world, "builtins:print", Args::new([call(world, "hermes_cli.config:color", Args::new([text("  (Custom top-level keys are supported and bridged to the environment for skills/external tools. Use --force to skip this notice.)"), world.get(&world.look_up("hermes_cli.config:Colors").await?, "DIM").await?])).await?])).await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        text("  (Use --force to skip this notice.)"),
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "DIM")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_dropped_shadow_notes`
fn dropped_shadow_notes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_config = locals.take("user_config");
        let key = locals.take("key");
        let legacy_key = locals.take("legacy_key");
        let drop_legacy_disabled = locals.take("drop_legacy_disabled");
        let notes = list(vec![]);
        if world.is_true(&legacy_key).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:_unset_nested",
                        Args::new([user_config.clone(), legacy_key.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &notes,
                    "append",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("  (removed the shadowed ");
                        shown_1 += &shown(world, &legacy_key, ' ', "").await?;
                        shown_1.push_str(" duplicate)");
                        Val::from(shown_1)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(
                        &drop_legacy_disabled,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.config:_locate_nested",
                            Args::new([
                                user_config.clone(),
                                call(
                                    world,
                                    "hermes_cli.config:_split_key_path",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &notes,
                    "append",
                    Args::new([text(
                        "  (removed the legacy `disabled` key, which would keep the server off)",
                    )]),
                )
                .await?;
        }
        Ok(notes.clone())
    })
}

/// `hermes_cli.config:set_config_value`
fn set_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut key = locals.take("key");
        let mut value = locals.take("value");
        let force = locals.take("force");
        if world
            .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:managed_error",
                Args::new([text("set configuration values")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let invalid_config_key_reason = world
            .look_up("hermes_cli.config_store:invalid_config_key_reason")
            .await?;
        let mut reason = Val::None;
        if world
            .is_true(&{
                reason = world
                    .call(
                        &invalid_config_key_reason,
                        "__call__",
                        Args::new([key.clone()]),
                    )
                    .await?;
                reason.clone()
            })
            .await?
        {
            call(
                world,
                "hermes_cli.config:_exit_invalid",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("✗ ");
                    shown_1 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config:_exit_if_key_managed",
            Args::new([key.clone(), text("set")]),
        )
        .await?;
        let mut exc = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_is_env_config_key",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?
        {
            let save_provider_env_credential = world
                .look_up("hermes_cli.credential_lifecycle:save_provider_env_credential")
                .await?;
            let mut done_2 = block(async {
                world
                    .call(
                        &save_provider_env_credential,
                        "__call__",
                        Args::new([
                            world.call(&key, "upper", Args::default()).await?,
                            value.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_3.clone());
                    done_2 = block(async {
                        call(
                            world,
                            "hermes_cli.config:_exit_invalid",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("✗ ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("✓ Set ");
                    shown_5 += &shown(world, &key, ' ', "").await?;
                    shown_5.push_str(" in ");
                    shown_5 += &shown(
                        world,
                        &call(world, "hermes_cli.config:get_env_path", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        let is_env_setting_key = world
            .look_up("hermes_cli.config_env_routing:is_env_setting_key")
            .await?;
        let save_env_setting = world
            .look_up("hermes_cli.config_env_routing:save_env_setting")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_env_setting_key, "__call__", Args::new([key.clone()]))
                    .await?,
            )
            .await?
        {
            let mut done_6 = block(async {
                world
                    .call(
                        &save_env_setting,
                        "__call__",
                        Args::new([key.clone(), value.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        call(
                            world,
                            "hermes_cli.config:_exit_invalid",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("✗ ");
                                shown_8 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("✓ Set ");
                    shown_9 += &shown(
                        world,
                        &world.call(&key, "upper", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str(" in ");
                    shown_9 += &shown(
                        world,
                        &call(world, "hermes_cli.config:get_env_path", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        let legacy_key = call(
            world,
            "hermes_cli.config:_legacy_gateway_platforms_key",
            Args::new([key.clone()]),
        )
        .await?;
        let [part_10, part_11] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:_redirect_platform_display_key",
                Args::new([key.clone()]),
            )
            .await?,
        )
        .await?;
        key = part_10;
        let redirect_note = part_11;
        if world.is_true(&redirect_note).await? {
            call(world, "builtins:print", Args::new([redirect_note.clone()])).await?;
        }
        let [part_12, part_13] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:_validate_config_key",
                Args::new([key.clone()]),
            )
            .await?,
        )
        .await?;
        let is_known = part_12;
        let suggestion = part_13;
        if !world.is_true(&is_known).await?
            && !world.is_true(&force).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config:_is_wrong_prefix_suggestion",
                        Args::new([key.clone(), suggestion.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let unknown_subkey_refusal = world
                .look_up("hermes_cli.config_key_notices:unknown_subkey_refusal")
                .await?;
            call(
                world,
                "hermes_cli.config:_exit_invalid",
                Args::new([world
                    .call(
                        &unknown_subkey_refusal,
                        "__call__",
                        Args::new([key.clone(), suggestion.clone()]),
                    )
                    .await?]),
            )
            .await?;
        }
        if equal(world, &key, &text("display.language")).await? {
            let display_language_error = world
                .look_up("hermes_cli.config_language:display_language_error")
                .await?;
            let language_error = world
                .call(
                    &display_language_error,
                    "__call__",
                    Args::new([value.clone()]),
                )
                .await?;
            if world.is_true(&language_error).await? {
                call(
                    world,
                    "hermes_cli.config:_exit_invalid",
                    Args::new([language_error.clone()]),
                )
                .await?;
            }
        }
        let masked_display_value = world
            .look_up("hermes_cli.config_secret_refs:masked_display_value")
            .await?;
        let config_path = call(world, "hermes_cli.config:get_config_path", Args::default()).await?;
        let mut route_notice = Val::None;
        let scope_14 = call(
            world,
            "hermes_cli.config:edit_for_config_set",
            Args::new([
                config_path.clone(),
                key.clone(),
                value.clone(),
                force.clone(),
            ]),
        )
        .await?;
        let entered_16 = enter(world, &scope_14).await?;
        let done_15 = block(async {
            let user_config = entered_16;
            let [part_17, part_18, part_19] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.config:_set_user_key",
                    Args::new([
                        config_path.clone(),
                        user_config.clone(),
                        key.clone(),
                        value.clone(),
                        legacy_key.clone(),
                        force.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            key = part_17;
            value = part_18;
            route_notice = part_19;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_14, done_15).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let env_var = call(
            world,
            "hermes_cli.config:terminal_config_env_var_for_key",
            Args::new([key.clone()]),
        )
        .await?;
        if world.is_true(&env_var).await? && (!equal(world, &key, &text("terminal.cwd")).await?) {
            call(
                world,
                "hermes_cli.config:save_env_value",
                Args::new([
                    env_var.clone(),
                    call(
                        world,
                        "hermes_cli.config:_terminal_env_value",
                        Args::new([value.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config:_touch_skin_file",
            Args::new([key.clone(), value.clone()]),
        )
        .await?;
        if equal(world, &key, &text("display.language")).await? {
            let reset_language_cache = world.look_up("agent.i18n:reset_language_cache").await?;
            world
                .call(&reset_language_cache, "__call__", Args::default())
                .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_20 = String::new();
                shown_20.push_str("✓ Set ");
                shown_20 += &shown(world, &key, ' ', "").await?;
                shown_20.push_str(" = ");
                shown_20 += &shown(
                    world,
                    &world
                        .call(
                            &masked_display_value,
                            "__call__",
                            Args::new([key.clone(), value.clone()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_20.push_str(" in ");
                shown_20 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.config:config_destination",
                        Args::new([config_path.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_20)
            }]),
        )
        .await?;
        if world.is_true(&route_notice).await? {
            call(world, "builtins:print", Args::new([route_notice.clone()])).await?;
        }
        if !world.is_true(&is_known).await? && !world.is_true(&force).await? {
            call(
                world,
                "hermes_cli.config:_print_unknown_key_notice",
                Args::new([key.clone(), suggestion.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_set_user_key`
fn set_user_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let mut user_config = locals.take("user_config");
        let mut key = locals.take("key");
        let mut value = locals.take("value");
        let legacy_key = locals.take("legacy_key");
        let force = locals.take("force");
        value = call(
            world,
            "hermes_cli.config:_coerce_config_set_value",
            Args::new([key.clone(), value.clone()]),
        )
        .await?;
        let model_val = world
            .call(&user_config, "get", Args::new([text("model")]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &world.call(&key, "strip", Args::default()).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        "startswith",
                        Args::new([text("model.")]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_instance(&model_val, &world.name("builtins:str")?)
                .await?
            && world.is_true(&model_val).await?
        {
            put_item(world, &user_config, &text("model"), {
                let new_1 = NewDict::default();
                new_1.put(text("default"), model_val.clone());
                new_1.done()
            })
            .await?;
        }
        let guard_section_overwrite = world
            .look_up("hermes_cli.config_section_guard:_guard_section_overwrite")
            .await?;
        key = world
            .call(
                &guard_section_overwrite,
                "__call__",
                Args::new([
                    key.clone(),
                    value.clone(),
                    user_config.clone(),
                    force.clone(),
                ]),
            )
            .await?;
        value = call(
            world,
            "hermes_cli.config:_refuse_container_type_mismatch",
            Args::new([
                key.clone(),
                value.clone(),
                user_config.clone(),
                force.clone(),
            ]),
        )
        .await?;
        let config_set_secret_value = world
            .look_up("hermes_cli.config_secret_refs:config_set_secret_value")
            .await?;
        value = world
            .call(
                &config_set_secret_value,
                "__call__",
                Args::new([key.clone(), value.clone(), user_config.clone()]),
            )
            .await?;
        let stale_route_notice = world
            .look_up("hermes_cli.config_route_guard:stale_route_notice")
            .await?;
        let route_notice = world
            .call(
                &stale_route_notice,
                "__call__",
                Args::new([user_config.clone(), key.clone(), value.clone()]),
            )
            .await?;
        let mut done_2 = block(async {
            call(
                world,
                "hermes_cli.config:_set_nested",
                Args::new([user_config.clone(), key.clone(), value.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    call(
                        world,
                        "hermes_cli.config:_exit_invalid",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("✗ ");
                            shown_4 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let drop_legacy_disabled_for_key = world
            .look_up("tools.mcp.models:drop_legacy_disabled_for_key")
            .await?;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config:_dropped_shadow_notes",
                Args::new([
                    user_config.clone(),
                    key.clone(),
                    legacy_key.clone(),
                    drop_legacy_disabled_for_key.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let note = thing_6;
            call(world, "builtins:print", Args::new([note.clone()])).await?;
        }
        if contains(
            world,
            &Val::tuple([text("model.api_base"), text("api_base")]),
            &world
                .call(
                    &world.call(&key, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            user_config = call(
                world,
                "hermes_cli.config:_normalize_root_model_keys",
                Args::new([user_config.clone()]),
            )
            .await?;
            key = text("model.base_url");
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  (note: 'api_base' is an alias — saved as model.base_url)",
                )]),
            )
            .await?;
        }
        let pinning_keys = world
            .look_up("hermes_cli.config_backend:pinning_keys")
            .await?;
        let scope_7 = world
            .call(&pinning_keys, "__call__", Args::new([key.clone()]))
            .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            call(
                world,
                "hermes_cli.config:_write_user_config",
                Args::new([config_path.clone(), user_config.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            key.clone(),
            value.clone(),
            route_notice.clone(),
        ]))
    })
}

/// `hermes_cli.config:get_config_value`
fn get_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut key = locals.take("key");
        let as_json = locals.take("as_json");
        let raw = locals.take("raw");
        let is_env_setting_key = world
            .look_up("hermes_cli.config_env_routing:is_env_setting_key")
            .await?;
        let read_env_setting = world
            .look_up("hermes_cli.config_env_routing:read_env_setting")
            .await?;
        let mut value = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_is_env_config_key",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?
        {
            let env_value = call(
                world,
                "hermes_cli.config:get_env_value",
                Args::new([world.call(&key, "upper", Args::default()).await?]),
            )
            .await?;
            value = if env_value.is_none() {
                world.look_up("hermes_cli.config:_MISSING").await?
            } else {
                env_value.clone()
            };
        } else if world
            .is_true(
                &world
                    .call(&is_env_setting_key, "__call__", Args::new([key.clone()]))
                    .await?,
            )
            .await?
        {
            let env_value = world
                .call(&read_env_setting, "__call__", Args::new([key.clone()]))
                .await?;
            value = if env_value.is_none() {
                world.look_up("hermes_cli.config:_MISSING").await?
            } else {
                env_value.clone()
            };
        } else {
            let legacy_key = call(
                world,
                "hermes_cli.config:_legacy_gateway_platforms_key",
                Args::new([key.clone()]),
            )
            .await?;
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.config:_redirect_platform_display_key",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?;
            key = part_1;
            let _unused = part_2;
            let config = call(world, "hermes_cli.config:load_config", Args::default()).await?;
            value = call(
                world,
                "hermes_cli.config:_get_nested",
                Args::new([config.clone(), key.clone()]),
            )
            .await?;
            if (is_same(&value, &world.look_up("hermes_cli.config:_MISSING").await?))
                && world.is_true(&legacy_key).await?
            {
                value = call(
                    world,
                    "hermes_cli.config:_get_nested",
                    Args::new([config.clone(), legacy_key.clone()]),
                )
                .await?;
            }
        }
        if is_same(&value, &world.look_up("hermes_cli.config:_MISSING").await?) {
            call(
                world,
                "hermes_cli.config:_exit_invalid",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("Config key not set: ");
                    shown_3 += &shown(world, &key, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        let redact_enabled = world.look_up("agent.redact:_redact_enabled").await?;
        let mask_secret = world.look_up("agent.redact:mask_secret").await?;
        if !world.is_true(&raw).await?
            && world
                .is_true(
                    &world
                        .call(&redact_enabled, "__call__", Args::default())
                        .await?,
                )
                .await?
        {
            let mut text_ = Val::None;
            if world
                .is_true(&{
                    text_ = call(
                        world,
                        "hermes_cli.config:_maskable_secret_text",
                        Args::new([value.clone()]),
                    )
                    .await?;
                    text_.clone()
                })
                .await?
            {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config:_is_secret_config_key",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.config:_ENV_PLACEHOLDER_RE")
                                        .await?,
                                    "match",
                                    Args::new([text_.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    value = world
                        .call(&mask_secret, "__call__", Args::new([text_.clone()]))
                        .await?;
                }
            } else {
                value = call(
                    world,
                    "hermes_cli.config:redact_config_value",
                    Args::new([value.clone()]),
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config:_format_config_get_value",
                Args::new([value.clone()]).with("as_json", as_json.clone()),
            )
            .await?])
            .with("flush", Val::Bool(true)),
        )
        .await?;
        if contains(
            world,
            &call(
                world,
                "hermes_cli.config:_known_top_level_keys",
                Args::default(),
            )
            .await?,
            &item(
                world,
                &call(
                    world,
                    "hermes_cli.config:_split_key_path",
                    Args::new([key.clone()]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?,
        )
        .await?
        {
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.config:_validate_config_key",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?;
            let is_known = part_4;
            let suggestion = part_5;
            if !world.is_true(&is_known).await? {
                call(world, "builtins:print", Args::new([call(world, "hermes_cli.config:color", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("⚠ '");
shown_6 += &shown(world, &key, ' ', "").await?;
shown_6.push_str("' is not a recognized config key — Hermes may not read it; the value printed above comes from your config file.");
Val::from(shown_6) }, world.get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW").await?])).await?]).with("file", world.look_up("sys:stderr").await?)).await?;
                if world.is_true(&suggestion).await? {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "hermes_cli.config:color",
                            Args::new([
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("  Did you mean: ");
                                    shown_7 += &shown(world, &suggestion, ' ', "").await?;
                                    Val::from(shown_7)
                                },
                                world
                                    .get(
                                        &world.look_up("hermes_cli.config:Colors").await?,
                                        "YELLOW",
                                    )
                                    .await?,
                            ]),
                        )
                        .await?])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:unset_config_value`
fn unset_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut key = locals.take("key");
        if world
            .is_true(&call(world, "hermes_cli.config:is_managed", Args::default()).await?)
            .await?
        {
            call(
                world,
                "hermes_cli.config:managed_error",
                Args::new([text("unset configuration values")]),
            )
            .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config:_exit_if_key_managed",
            Args::new([key.clone(), text("unset")]),
        )
        .await?;
        let mut found = Val::None;
        let mut exc = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config:_is_env_config_key",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?
        {
            let remove_provider_env_credential = world
                .look_up("hermes_cli.credential_lifecycle:remove_provider_env_credential")
                .await?;
            let mut done_1 = block(async {
                found = world
                    .call(
                        &world
                            .call(
                                &remove_provider_env_credential,
                                "__call__",
                                Args::new([world.call(&key, "upper", Args::default()).await?]),
                            )
                            .await?,
                        "get",
                        Args::new([text("found")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        call(
                            world,
                            "hermes_cli.config:_exit_invalid",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("✗ ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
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
            if !world.is_true(&found).await? {
                call(
                    world,
                    "hermes_cli.config:_exit_invalid",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("Config key not set: ");
                        shown_4 += &shown(world, &key, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("✓ Unset ");
                    shown_5 += &shown(world, &key, ' ', "").await?;
                    shown_5.push_str(" from ");
                    shown_5 += &shown(
                        world,
                        &call(world, "hermes_cli.config:get_env_path", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        let is_env_setting_key = world
            .look_up("hermes_cli.config_env_routing:is_env_setting_key")
            .await?;
        let remove_env_setting = world
            .look_up("hermes_cli.config_env_routing:remove_env_setting")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_env_setting_key, "__call__", Args::new([key.clone()]))
                    .await?,
            )
            .await?
        {
            let mut done_6 = block(async {
                found = world
                    .call(&remove_env_setting, "__call__", Args::new([key.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        call(
                            world,
                            "hermes_cli.config:_exit_invalid",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("✗ ");
                                shown_8 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !world.is_true(&found).await? {
                call(
                    world,
                    "hermes_cli.config:_exit_invalid",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("Config key not set: ");
                        shown_9 += &shown(world, &key, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("✓ Unset ");
                    shown_10 += &shown(world, &key, ' ', "").await?;
                    shown_10.push_str(" from ");
                    shown_10 += &shown(
                        world,
                        &call(world, "hermes_cli.config:get_env_path", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        let config_path = call(world, "hermes_cli.config:get_config_path", Args::default()).await?;
        let scope_11 = call(
            world,
            "hermes_cli.config:user_config_edit",
            Args::new([config_path.clone()]),
        )
        .await?;
        let entered_13 = enter(world, &scope_11).await?;
        let done_12 = block(async {
            let user_config = entered_13;
            key = call(
                world,
                "hermes_cli.config:_unset_user_key",
                Args::new([config_path.clone(), user_config.clone(), key.clone()]),
            )
            .await?;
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
            "builtins:print",
            Args::new([{
                let mut shown_14 = String::new();
                shown_14.push_str("✓ Unset ");
                shown_14 += &shown(world, &key, ' ', "").await?;
                shown_14.push_str(" from ");
                shown_14 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.config:config_destination",
                        Args::new([config_path.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_14)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_unset_user_key`
fn unset_user_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let user_config = locals.take("user_config");
        let mut key = locals.take("key");
        let legacy_key = call(
            world,
            "hermes_cli.config:_legacy_gateway_platforms_key",
            Args::new([key.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:_redirect_platform_display_key",
                Args::new([key.clone()]),
            )
            .await?,
        )
        .await?;
        key = part_1;
        let redirect_note = part_2;
        if world.is_true(&redirect_note).await? {
            call(
                world,
                "builtins:print",
                Args::new([world
                    .call(
                        &redirect_note,
                        "replace",
                        Args::new([text("saved as"), text("resolved as")]),
                    )
                    .await?]),
            )
            .await?;
        }
        let mut removed = call(
            world,
            "hermes_cli.config:_unset_nested",
            Args::new([user_config.clone(), key.clone()]),
        )
        .await?;
        if world.is_true(&legacy_key).await? {
            removed = {
                let first_3 = call(
                    world,
                    "hermes_cli.config:_unset_nested",
                    Args::new([user_config.clone(), legacy_key.clone()]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    removed.clone()
                }
            };
        }
        let left_core_terminal_keys = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE_TERMINAL_KEYS")
            .await?;
        let env_var = {
            let first_4 = call(
                world,
                "hermes_cli.config:terminal_config_env_var_for_key",
                Args::new([key.clone()]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(&left_core_terminal_keys, "get", Args::new([key.clone()]))
                    .await?
            }
        };
        if world.is_true(&env_var).await? && (!equal(world, &key, &text("terminal.cwd")).await?) {
            removed = {
                let first_5 = call(
                    world,
                    "hermes_cli.config:remove_env_value",
                    Args::new([env_var.clone()]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    removed.clone()
                }
            };
        }
        if !world.is_true(&removed).await? {
            call(
                world,
                "hermes_cli.config:_exit_invalid",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("Config key not set: ");
                    shown_6 += &shown(world, &key, ' ', "").await?;
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config:_write_user_config",
            Args::new([config_path.clone(), user_config.clone()]),
        )
        .await?;
        Ok(key.clone())
    })
}

/// `hermes_cli.config:_usage_exit`
fn usage_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let usage = locals.take("usage");
        let examples = locals.take("examples");
        let extra = locals.take("extra");
        call(world, "builtins:print", Args::new([usage.clone()])).await?;
        call(world, "builtins:print", Args::default()).await?;
        call(world, "builtins:print", Args::new([text("Examples:")])).await?;
        let mut line = Val::None;
        let mut each_1 = Each::of(world, &examples).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            line = thing_2;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  ");
                    shown_3 += &shown(world, &line, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        let mut each_4 = Each::of(world, &{
            let first_6 = extra.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            line = thing_5;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_run_write_command`
fn run_write_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let mut done_1 = block(async {
            world
                .call(&fn_, "__call__", Args::default().all(&args_, world).await?)
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.config:_exit_invalid",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("✗ ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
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

/// `hermes_cli.config:_cmd_config_get`
fn cmd_config_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let key = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("key"), Val::None]),
        )
        .await?;
        if !world.is_true(&key).await? {
            call(
                world,
                "hermes_cli.config:_usage_exit",
                Args::default()
                    .all(&world.look_up("hermes_cli.config:_USAGE_GET").await?, world)
                    .await?,
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config:get_config_value",
            Args::new([key.clone()])
                .with(
                    "as_json",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .with(
                    "raw",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("raw"), Val::Bool(false)]),
                        )
                        .await?]),
                    )
                    .await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_cmd_config_set`
fn cmd_config_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("key"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("value"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let key = part_1;
        let value = part_2;
        if !world.is_true(&key).await? || value.is_none() {
            call(
                world,
                "hermes_cli.config:_usage_exit",
                Args::default()
                    .all(&world.look_up("hermes_cli.config:_USAGE_SET").await?, world)
                    .await?,
            )
            .await?;
        }
        let set_config_value_live = world
            .look_up("hermes_cli.gateway_platform_live:set_config_value_live")
            .await?;
        call(
            world,
            "hermes_cli.config:_run_write_command",
            Args::new([
                set_config_value_live.clone(),
                key.clone(),
                value.clone(),
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([args_.clone(), text("force"), Val::Bool(false)]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_cmd_config_unset`
fn cmd_config_unset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let key = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("key"), Val::None]),
        )
        .await?;
        if !world.is_true(&key).await? {
            call(
                world,
                "hermes_cli.config:_usage_exit",
                Args::default()
                    .all(
                        &world.look_up("hermes_cli.config:_USAGE_UNSET").await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config:_run_write_command",
            Args::new([
                world
                    .look_up("hermes_cli.config:unset_config_value")
                    .await?,
                key.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_tools_suffix`
fn tools_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let info = locals.take("info");
        let fmt = locals.take("fmt");
        let tools = world
            .call(&info, "get", Args::new([text("tools"), list(vec![])]))
            .await?;
        Ok(if world.is_true(&tools).await? {
            world
                .call(
                    &fmt,
                    "format",
                    Args::new([world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([item(
                                world,
                                &tools,
                                &slice(world, Val::None, Val::Int(2), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?]),
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.config:_print_banner`
fn print_banner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config:color",
                Args::new([
                    text_.clone(),
                    world
                        .get(&world.look_up("hermes_cli.config:Colors").await?, "CYAN")
                        .await?,
                    world
                        .get(&world.look_up("hermes_cli.config:Colors").await?, "BOLD")
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_cmd_config_migrate`
fn cmd_config_migrate(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.config:_print_banner",
            Args::new([text("🔄 Checking configuration for updates...")]),
        )
        .await?;
        let missing_env = call(
            world,
            "hermes_cli.config:get_missing_env_vars",
            Args::default().with("required_only", Val::Bool(false)),
        )
        .await?;
        let missing_config = call(
            world,
            "hermes_cli.config:get_missing_config_fields",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:check_config_version",
                Args::default().with("raise_on_parse_error", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let current_ver = part_1;
        let latest_ver = part_2;
        let migration_due = world
            .look_up("hermes_cli.config_migrations:migration_due")
            .await?;
        if !world.is_true(&missing_env).await?
            && !world.is_true(&missing_config).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &migration_due,
                            "__call__",
                            Args::new([current_ver.clone(), latest_ver.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        text("✓ Configuration is up to date!"),
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "GREEN")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            call(world, "builtins:print", Args::default()).await?;
            return Ok(Val::None);
        }
        if ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_lt).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  Config version: ");
                    shown_3 += &shown(world, &current_ver, ' ', "").await?;
                    shown_3.push_str(" → ");
                    shown_3 += &shown(world, &latest_ver, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        if world.is_true(&missing_config).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("\n  ");
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([missing_config.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" new config option(s) will be added with defaults");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        let required_missing = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &missing_env).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let v = thing_7;
                if !(world
                    .is_true(
                        &world
                            .call(&v, "get", Args::new([text("is_required")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_5.push(v.clone());
            }
            all_5
        });
        let optional_missing = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &missing_env).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let v = thing_10;
                if !(!(world
                    .is_true(
                        &world
                            .call(&v, "get", Args::new([text("is_required")]))
                            .await?,
                    )
                    .await?)
                    && !(world
                        .is_true(&world.call(&v, "get", Args::new([text("advanced")])).await?)
                        .await?))
                {
                    continue;
                }
                all_8.push(v.clone());
            }
            all_8
        });
        let mut var = Val::None;
        let mut each_11 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("⚠️  {} required API key(s) missing:"),
                    required_missing.clone(),
                    text(""),
                ]),
                Val::tuple([
                    text("ℹ️  {} optional API key(s) not configured:"),
                    optional_missing.clone(),
                    text(" (enables: {})"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14, part_15] = unpack(world, &thing_12).await?;
            let heading = part_13;
            let group = part_14;
            let suffix = part_15;
            if world.is_true(&group).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("\n  ");
                        shown_16 += &shown(
                            world,
                            &world
                                .call(
                                    &heading,
                                    "format",
                                    Args::new([call(
                                        world,
                                        "builtins:len",
                                        Args::new([group.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?;
                let mut each_17 = Each::of(world, &group).await?;
                while let Some(thing_18) = each_17.next(world).await? {
                    var = thing_18;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("     • ");
                            shown_19 +=
                                &shown(world, &item(world, &var, &text("name")).await?, ' ', "")
                                    .await?;
                            shown_19 += &shown(
                                world,
                                &if world.is_true(&suffix).await? {
                                    call(
                                        world,
                                        "hermes_cli.config:_tools_suffix",
                                        Args::new([var.clone(), suffix.clone()]),
                                    )
                                    .await?
                                } else {
                                    text("")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_19)
                        }]),
                    )
                    .await?;
                }
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        let results = call(
            world,
            "hermes_cli.config:migrate_config",
            Args::default()
                .with("interactive", Val::Bool(true))
                .with("quiet", Val::Bool(false)),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let stopped = Val::Bool(
            !world
                .call(&results, "get", Args::new([text("failed_step")]))
                .await?
                .is_none(),
        );
        if (world
            .is_true(&item(world, &results, &text("env_added")).await?)
            .await?
            || world
                .is_true(&item(world, &results, &text("config_added")).await?)
                .await?)
            && !world.is_true(&stopped).await?
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        text("✓ Configuration updated!"),
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "GREEN")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        if world
            .is_true(&item(world, &results, &text("warnings")).await?)
            .await?
        {
            call(world, "builtins:print", Args::default()).await?;
            let mut each_20 =
                Each::of(world, &item(world, &results, &text("warnings")).await?).await?;
            while let Some(thing_21) = each_20.next(world).await? {
                let warning = thing_21;
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.config:color",
                        Args::new([
                            {
                                let mut shown_22 = String::new();
                                shown_22.push_str("  ⚠️  ");
                                shown_22 += &shown(world, &warning, ' ', "").await?;
                                Val::from(shown_22)
                            },
                            world
                                .get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&stopped).await? {
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_cmd_config_check`
fn cmd_config_check(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.config:_print_banner",
            Args::new([text("📋 Configuration Status")]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config:check_config_version",
                Args::default().with("raise_on_parse_error", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let current_ver = part_1;
        let latest_ver = part_2;
        if ordered(world, &current_ver, &latest_ver, std::cmp::Ordering::is_ge).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  Config version: ");
                    shown_3 += &shown(world, &current_ver, ' ', "").await?;
                    shown_3.push_str(" ✓");
                    Val::from(shown_3)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("  Config version: ");
                            shown_4 += &shown(world, &current_ver, ' ', "").await?;
                            shown_4.push_str(" → ");
                            shown_4 += &shown(world, &latest_ver, ' ', "").await?;
                            shown_4.push_str(" (update available)");
                            Val::from(shown_4)
                        },
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        let groups = Val::tuple([
            Val::tuple([
                text("Required"),
                world.look_up("hermes_cli.config:REQUIRED_ENV_VARS").await?,
                world.closure(
                    "hermes_cli.config:_cmd_config_check.<locals>.<lambda>",
                    &[],
                    cmd_config_check_lambda,
                    vec![
                        Param {
                            name: "n",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "i",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[],
                ),
            ]),
            Val::tuple([
                text("Optional"),
                world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                world.closure(
                    "hermes_cli.config:_cmd_config_check.<locals>.<lambda>",
                    &[],
                    cmd_config_check_lambda_2,
                    vec![
                        Param {
                            name: "n",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "i",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[],
                ),
            ]),
        ]);
        let mut var_name = Val::None;
        let mut info = Val::None;
        let mut each_5 = Each::of(world, &groups).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8, part_9] = unpack(world, &thing_6).await?;
            let title = part_7;
            let table = part_8;
            let missing_line = part_9;
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("  ");
                            shown_10 += &shown(world, &title, ' ', "").await?;
                            shown_10.push_str(":");
                            Val::from(shown_10)
                        },
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "BOLD")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            let mut each_11 =
                Each::of(world, &world.call(&table, "items", Args::default()).await?).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                var_name = part_13;
                info = part_14;
                call(
                    world,
                    "builtins:print",
                    Args::new([
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.config:get_env_value",
                                    Args::new([var_name.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            {
                                let mut shown_15 = String::new();
                                shown_15.push_str("    ✓ ");
                                shown_15 += &shown(world, &var_name, ' ', "").await?;
                                Val::from(shown_15)
                            }
                        } else {
                            world
                                .call(
                                    &missing_line,
                                    "__call__",
                                    Args::new([var_name.clone(), info.clone()]),
                                )
                                .await?
                        },
                    ]),
                )
                .await?;
            }
        }
        let missing_config = call(
            world,
            "hermes_cli.config:get_missing_config_fields",
            Args::default(),
        )
        .await?;
        if world.is_true(&missing_config).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        {
                            let mut shown_16 = String::new();
                            shown_16.push_str("  ");
                            shown_16 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([missing_config.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str(" new config option(s) available");
                            Val::from(shown_16)
                        },
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("    Run 'hermes config migrate' to add them")]),
            )
            .await?;
        }
        let config_check_diagnostics = world
            .look_up("hermes_cli.config_check_diagnostics:config_check_diagnostics")
            .await?;
        let diagnostics = world
            .call(
                &config_check_diagnostics,
                "__call__",
                Args::new([
                    call(
                        world,
                        "hermes_cli.config:read_raw_config_readonly",
                        Args::default(),
                    )
                    .await?,
                    world.look_up("hermes_cli.config:get_env_value").await?,
                ]),
            )
            .await?;
        if world.is_true(&diagnostics).await? {
            call(world, "builtins:print", Args::default()).await?;
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config:color",
                    Args::new([
                        text("  Saved configuration:"),
                        world
                            .get(&world.look_up("hermes_cli.config:Colors").await?, "BOLD")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            let mut each_17 = Each::of(world, &diagnostics).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let diagnostic = thing_18;
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.config:color",
                        Args::new([
                            {
                                let mut shown_19 = String::new();
                                shown_19.push_str("    ⚠ ");
                                shown_19 += &shown(world, &diagnostic, ' ', "").await?;
                                Val::from(shown_19)
                            },
                            world
                                .get(&world.look_up("hermes_cli.config:Colors").await?, "YELLOW")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_cmd_config_check.<locals>.<lambda>`
fn cmd_config_check_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        Ok(call(
            world,
            "hermes_cli.config:color",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("    ✗ ");
                    shown_1 += &shown(world, &n, ' ', "").await?;
                    shown_1.push_str(" (missing)");
                    Val::from(shown_1)
                },
                world
                    .get(&world.look_up("hermes_cli.config:Colors").await?, "RED")
                    .await?,
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.config:_cmd_config_check.<locals>.<lambda>`
fn cmd_config_check_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        let i = locals.take("i");
        Ok(call(
            world,
            "hermes_cli.config:color",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("    ○ ");
                    shown_1 += &shown(world, &n, ' ', "").await?;
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.config:_tools_suffix",
                            Args::new([i.clone(), text(" → {}")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                },
                world
                    .get(&world.look_up("hermes_cli.config:Colors").await?, "DIM")
                    .await?,
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.config:_cmd_config_show`
fn cmd_config_show(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let show_config = world.look_up("hermes_cli.config_show:show_config").await?;
        world
            .call(&show_config, "__call__", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:<lambda>:3340`
fn lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "hermes_cli.config:_cmd_config_show", Args::default()).await?)
    })
}

/// `hermes_cli.config:<lambda>:3341`
fn lambda_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "hermes_cli.config:_cmd_config_show", Args::default()).await?)
    })
}

/// `hermes_cli.config:<lambda>:3342`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "hermes_cli.config:edit_config", Args::default()).await?)
    })
}

/// `hermes_cli.config:<lambda>:3346`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:print",
            Args::new([call(world, "hermes_cli.config:get_config_path", Args::default()).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.config:<lambda>:3347`
fn lambda_5(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:print",
            Args::new([call(world, "hermes_cli.config:get_env_path", Args::default()).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.config:config_command`
fn config_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let subcmd = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("config_command"), Val::None]),
        )
        .await?;
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.config:_CONFIG_SUBCOMMANDS")
                    .await?,
                "get",
                Args::new([subcmd.clone()]),
            )
            .await?;
        if !handler.is_none() {
            let mut done_1 = block(async {
                world
                    .call(&handler, "__call__", Args::new([args_.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.look_up("hermes_cli.config:ConfigWriteError").await?,
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Error: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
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
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Unknown config command: ");
                shown_4 += &shown(world, &subcmd, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([world.look_up("hermes_cli.config:_CONFIG_USAGE").await?]),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config:_is_plugin_dir_name`
fn is_plugin_dir_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&name, "startswith", Args::new([text("__")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(&name, "endswith", Args::new([text("__")]))
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `hermes_cli.config:platform_manifest_secret_envs`
fn platform_manifest_secret_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let source = locals.take("source");
        let strict = locals.take("strict");
        if (equal(world, &source, &text("bundled")).await?)
            && (!world
                .look_up("hermes_cli.config:BUNDLED_PLATFORM_SECRET_ENVS")
                .await?
                .is_none())
        {
            return call(
                world,
                "builtins:frozenset",
                Args::new([op(
                    world,
                    Op::Sub,
                    &world
                        .look_up("hermes_cli.config:BUNDLED_PLATFORM_SECRET_ENVS")
                        .await?,
                    &set(world, {
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.config:core_declared_env_names",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let n = thing_3;
                            all_1.push(world.call(&n, "upper", Args::default()).await?);
                        }
                        all_1
                    })
                    .await?,
                )
                .await?]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.config:_manifest_secret_envs",
            Args::new([call(
                world,
                "hermes_cli.config:_platform_plugin_manifests",
                Args::new([home.clone(), source.clone()]).with("strict", strict.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.config:platform_manifest_secret_scan`
fn platform_manifest_secret_scan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let skipped = list(vec![]);
        let names = call(
            world,
            "hermes_cli.config:_manifest_secret_envs",
            Args::new([call(
                world,
                "hermes_cli.config:_platform_plugin_manifests",
                Args::new([home.clone(), text("user")])
                    .with("strict", Val::Bool(true))
                    .with("skipped", skipped.clone()),
            )
            .await?]),
        )
        .await?;
        Ok(Val::tuple([
            names.clone(),
            Val::Bool(!world.is_true(&skipped).await?),
        ]))
    })
}

/// `hermes_cli.config:_inject_platform_plugin_env_vars`
fn inject_platform_plugin_env_vars(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut bundled = list(vec![]);
        let mut done_1 = block(async {
            bundled = call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "hermes_cli.config:_platform_plugin_manifests",
                    Args::default()
                        .with("source", text("bundled"))
                        .with("strict", Val::Bool(true)),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    bundled = Val::None;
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
        let mut manifests = call(
            world,
            "builtins:list",
            Args::new([{
                let first_3 = bundled.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let mut each_4 = Each::of(
            world,
            &if bundled.is_none() {
                Val::tuple([text("bundled"), text("user")])
            } else {
                Val::tuple([text("user")])
            },
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let source = thing_5;
            let mut done_6 = block(async {
                manifests = change(
                    world,
                    Op::Add,
                    &manifests,
                    &call(
                        world,
                        "builtins:list",
                        Args::new([call(
                            world,
                            "hermes_cli.config:_platform_plugin_manifests",
                            Args::default().with("source", source.clone()),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        world
            .call(
                &world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                "update",
                Args::new([{
                    let new_8 = NewDict::default();
                    let mut each_9 = Each::of(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.config:_manifest_env_info",
                                    Args::new([manifests.clone()]),
                                )
                                .await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                        let k = part_11;
                        let v = part_12;
                        if !(!contains(
                            world,
                            &world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?,
                            &k,
                        )
                        .await?)
                        {
                            continue;
                        }
                        new_8.put(k.clone(), v.clone());
                    }
                    new_8.done()
                }]),
            )
            .await?;
        Ok(if !bundled.is_none() {
            call(
                world,
                "hermes_cli.config:_manifest_secret_envs",
                Args::new([
                    bundled.clone(),
                    world
                        .look_up("hermes_cli.config:_STATIC_CORE_ENV_NAMES")
                        .await?,
                ]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.config:_manifest_env_info`
fn manifest_env_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifests = locals.take("manifests");
        let info = NewDict::default().done();
        let mut name = Val::None;
        let mut is_secret = Val::None;
        let mut meta = Val::None;
        let mut each_1 = Each::of(world, &manifests).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let dir_name = part_3;
            let manifest = part_4;
            let label = {
                let first_6 = world
                    .call(&manifest, "get", Args::new([text("label")]))
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    {
                        let first_5 = world
                            .call(&manifest, "get", Args::new([text("name")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            dir_name.clone()
                        }
                    }
                }
            };
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config:_platform_manifest_env_entries",
                    Args::new([manifest.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
                name = part_9;
                is_secret = part_10;
                meta = part_11;
                world
                    .call(
                        &info,
                        "setdefault",
                        Args::new([name.clone(), {
                            let new_12 = NewDict::default();
                            new_12.put(text("description"), {
                                let first_14 = world
                                    .call(&meta, "get", Args::new([text("description")]))
                                    .await?;
                                if world.is_true(&first_14).await? {
                                    first_14
                                } else {
                                    {
                                        let mut shown_13 = String::new();
                                        shown_13 += &shown(world, &label, ' ', "").await?;
                                        shown_13.push_str(" configuration");
                                        Val::from(shown_13)
                                    }
                                }
                            });
                            new_12.put(text("prompt"), {
                                let first_15 = world
                                    .call(&meta, "get", Args::new([text("prompt")]))
                                    .await?;
                                if world.is_true(&first_15).await? {
                                    first_15
                                } else {
                                    name.clone()
                                }
                            });
                            new_12.put(text("url"), {
                                let first_16 =
                                    world.call(&meta, "get", Args::new([text("url")])).await?;
                                if world.is_true(&first_16).await? {
                                    first_16
                                } else {
                                    Val::None
                                }
                            });
                            new_12.put(text("password"), is_secret.clone());
                            new_12.put(text("category"), {
                                let first_17 = world
                                    .call(&meta, "get", Args::new([text("category")]))
                                    .await?;
                                if world.is_true(&first_17).await? {
                                    first_17
                                } else {
                                    text("messaging")
                                }
                            });
                            new_12.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(info.clone())
    })
}

/// `hermes_cli.config:__getattr__`
fn getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if equal(world, &name, &text("CORE_DECLARED_ENV_NAMES")).await? {
            return call(
                world,
                "hermes_cli.config:core_declared_env_names",
                Args::default(),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("module ");
                    shown_1 += &shown(world, &text("hermes_cli.config"), 'r', "").await?;
                    shown_1.push_str(" has no attribute ");
                    shown_1 += &shown(world, &name, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config:is_uv_tool_install", is_uv_tool_install),
    code!(
        "hermes_cli.config:is_unsupported_install_method",
        is_unsupported_install_method
    ),
    code!(
        "hermes_cli.config:format_unsupported_install_warning",
        format_unsupported_install_warning
    ),
    code!(
        "hermes_cli.config:_env_var_policy_name",
        env_var_policy_name
    ),
    code!(
        "hermes_cli.config:validate_env_var_name_for_write",
        validate_env_var_name_for_write
    ),
    code!(
        "hermes_cli.config:get_managed_update_command",
        get_managed_update_command
    ),
    code!(
        "hermes_cli.config:_install_method_stamp",
        install_method_stamp
    ),
    code!(
        "hermes_cli.config:detect_install_method",
        detect_install_method
    ),
    code!(
        "hermes_cli.config:_running_in_container",
        running_in_container
    ),
    code!(
        "hermes_cli.config:is_nix_install_method",
        is_nix_install_method
    ),
    code!(
        "hermes_cli.config:recommended_update_command_for_method",
        recommended_update_command_for_method
    ),
    code!(
        "hermes_cli.config:recommended_update_command",
        recommended_update_command
    ),
    code!(
        "hermes_cli.config:format_docker_update_message",
        format_docker_update_message
    ),
    code!(
        "hermes_cli.config:format_managed_message",
        format_managed_message
    ),
    code!("hermes_cli.config:managed_error", managed_error),
    code!(
        "hermes_cli.config:get_container_exec_info",
        get_container_exec_info
    ),
    code!(
        "hermes_cli.config:require_parseable_user_config",
        require_parseable_user_config
    ),
    code!("hermes_cli.config:seed_config_file", seed_config_file),
    code!(
        "hermes_cli.config:get_missing_env_vars",
        get_missing_env_vars
    ),
    code!("hermes_cli.config:_split_key_path", split_key_path),
    code!(
        "hermes_cli.config:_greedy_literal_match",
        greedy_literal_match
    ),
    code!("hermes_cli.config:_phantom_sibling", phantom_sibling),
    code!("hermes_cli.config:_set_nested", set_nested),
    code!(
        "hermes_cli.config:clear_model_endpoint_credentials",
        clear_model_endpoint_credentials
    ),
    code!("hermes_cli.config:_locate_nested", locate_nested),
    code!("hermes_cli.config:_get_nested", get_nested),
    code!("hermes_cli.config:_unset_nested", unset_nested),
    code!(
        "hermes_cli.config:_format_config_get_value",
        format_config_get_value
    ),
    code!(
        "hermes_cli.config:get_missing_config_fields",
        get_missing_config_fields
    ),
    code!(
        "hermes_cli.config:get_missing_skill_config_vars",
        get_missing_skill_config_vars
    ),
    code!("hermes_cli.config:_require_fields", require_fields),
    code!(
        "hermes_cli.config:_validate_entry_list",
        validate_entry_list
    ),
    code!(
        "hermes_cli.config:_validate_custom_providers",
        validate_custom_providers
    ),
    code!(
        "hermes_cli.config:_validate_fallback_model",
        validate_fallback_model
    ),
    code!(
        "hermes_cli.config:validate_config_structure",
        validate_config_structure
    ),
    code!(
        "hermes_cli.config:print_config_warnings",
        print_config_warnings
    ),
    code!(
        "hermes_cli.config:warn_deprecated_cwd_env_vars",
        warn_deprecated_cwd_env_vars
    ),
    code!("hermes_cli.config:_persist_migration", persist_migration),
    code!(
        "hermes_cli.config:_prompt_and_save_env",
        prompt_and_save_env
    ),
    code!("hermes_cli.config:_ask_yes_no", ask_yes_no),
    code!("hermes_cli.config:migrate_config", migrate_config),
    code!(
        "hermes_cli.config:_warn_invalid_platform_toolsets",
        warn_invalid_platform_toolsets
    ),
    code!("hermes_cli.config:_offer_list", offer_list),
    code!(
        "hermes_cli.config:_offer_new_optional_env_vars",
        offer_new_optional_env_vars
    ),
    code!(
        "hermes_cli.config:_offer_skill_config_vars",
        offer_skill_config_vars
    ),
    code!("hermes_cli.config:_strip_dotted_keys", strip_dotted_keys),
    code!("hermes_cli.config:_env_expand_match", env_expand_match),
    code!(
        "hermes_cli.config:_items_by_unique_name",
        items_by_unique_name
    ),
    code!(
        "hermes_cli.config:_preserve_env_ref_templates",
        preserve_env_ref_templates
    ),
    code!(
        "hermes_cli.config:_explicit_config_paths",
        explicit_config_paths
    ),
    code!(
        "hermes_cli.config:_strip_default_values",
        strip_default_values
    ),
    code!(
        "hermes_cli.config:split_model_config_default",
        split_model_config_default
    ),
    code!(
        "hermes_cli.config:require_writable_config",
        require_writable_config
    ),
    code!("hermes_cli.config:_write_config_state", write_config_state),
    code!("hermes_cli.config:atomic_config_write", atomic_config_write),
    code!(
        "hermes_cli.config:atomic_config_replace",
        atomic_config_replace
    ),
    code!("hermes_cli.config:_ensure_dict", ensure_dict),
    code!(
        "hermes_cli.config:write_platform_config_field",
        write_platform_config_field
    ),
    code!(
        "hermes_cli.config:_strip_managed_keys_for_save",
        strip_managed_keys_for_save
    ),
    code!(
        "hermes_cli.config:_commented_sections_for_save",
        commented_sections_for_save
    ),
    code!("hermes_cli.config:save_config", save_config),
    code!("hermes_cli.config:_parse_env_value", parse_env_value),
    code!(
        "hermes_cli.config:invalidate_env_cache",
        invalidate_env_cache
    ),
    code!("hermes_cli.config:sanitize_env_file", sanitize_env_file),
    code!("hermes_cli.config:_read_env_lines", read_env_lines),
    code!("hermes_cli.config:user_config_edit", user_config_edit),
    code!("hermes_cli.config:_env_write_lock", env_write_lock),
    code!("hermes_cli.config:_write_env_lines", write_env_lines),
    code!("hermes_cli.config:_quote_env_value", quote_env_value),
    code!(
        "hermes_cli.config:_env_line_defines_key",
        env_line_defines_key
    ),
    code!("hermes_cli.config:_publish_env_value", publish_env_value),
    code!("hermes_cli.config:env_write_refusal", env_write_refusal),
    code!("hermes_cli.config:_env_write_blocked", env_write_blocked),
    code!(
        "hermes_cli.config:require_env_writable",
        require_env_writable
    ),
    code!("hermes_cli.config:_managed_source", managed_source),
    code!("hermes_cli.config:save_env_value", save_env_value),
    code!(
        "hermes_cli.config:custom_endpoint_key_env",
        custom_endpoint_key_env
    ),
    code!("hermes_cli.config:remove_env_value", remove_env_value),
    code!(
        "hermes_cli.config:_write_anthropic_slots",
        write_anthropic_slots
    ),
    code!(
        "hermes_cli.config:save_anthropic_oauth_token",
        save_anthropic_oauth_token
    ),
    code!(
        "hermes_cli.config:use_anthropic_claude_code_credentials",
        use_anthropic_claude_code_credentials
    ),
    code!(
        "hermes_cli.config:save_anthropic_api_key",
        save_anthropic_api_key
    ),
    code!(
        "hermes_cli.config:save_env_value_secure",
        save_env_value_secure
    ),
    code!("hermes_cli.config:reload_env", reload_env),
    code!(
        "hermes_cli.config:get_env_value_prefer_dotenv",
        get_env_value_prefer_dotenv
    ),
    code!("hermes_cli.config:redact_key", redact_key),
    code!("hermes_cli.config:edit_config", edit_config),
    code!(
        "hermes_cli.config:_default_value_for_key",
        default_value_for_key
    ),
    code!(
        "hermes_cli.config:_known_top_level_keys",
        known_top_level_keys
    ),
    code!(
        "hermes_cli.config:_suggest_closest_key",
        suggest_closest_key
    ),
    code!(
        "hermes_cli.config:_validate_config_key",
        validate_config_key
    ),
    code!(
        "hermes_cli.config:_validate_schema_key",
        validate_schema_key
    ),
    code!(
        "hermes_cli.config:_is_wrong_prefix_suggestion",
        is_wrong_prefix_suggestion
    ),
    code!(
        "hermes_cli.config:_looks_structured_value",
        looks_structured_value
    ),
    code!(
        "hermes_cli.config:_coerce_config_set_value",
        coerce_config_set_value
    ),
    code!(
        "hermes_cli.config:_expected_container_type",
        expected_container_type
    ),
    code!(
        "hermes_cli.config:_refuse_container_type_mismatch",
        refuse_container_type_mismatch
    ),
    code!(
        "hermes_cli.config:_redirect_platform_display_key",
        redirect_platform_display_key
    ),
    code!(
        "hermes_cli.config:_legacy_gateway_platforms_key",
        legacy_gateway_platforms_key
    ),
    code!(
        "hermes_cli.config:_exit_if_key_managed",
        exit_if_key_managed
    ),
    code!("hermes_cli.config:_touch_skin_file", touch_skin_file),
    code!("hermes_cli.config:_exit_invalid", exit_invalid),
    code!("hermes_cli.config:_write_user_config", write_user_config),
    code!(
        "hermes_cli.config:_print_unknown_key_notice",
        print_unknown_key_notice
    ),
    code!(
        "hermes_cli.config:_dropped_shadow_notes",
        dropped_shadow_notes
    ),
    code!("hermes_cli.config:set_config_value", set_config_value),
    code!("hermes_cli.config:_set_user_key", set_user_key),
    code!("hermes_cli.config:get_config_value", get_config_value),
    code!("hermes_cli.config:unset_config_value", unset_config_value),
    code!("hermes_cli.config:_unset_user_key", unset_user_key),
    code!("hermes_cli.config:_usage_exit", usage_exit),
    code!("hermes_cli.config:_run_write_command", run_write_command),
    code!("hermes_cli.config:_cmd_config_get", cmd_config_get),
    code!("hermes_cli.config:_cmd_config_set", cmd_config_set),
    code!("hermes_cli.config:_cmd_config_unset", cmd_config_unset),
    code!("hermes_cli.config:_tools_suffix", tools_suffix),
    code!("hermes_cli.config:_print_banner", print_banner),
    code!("hermes_cli.config:_cmd_config_migrate", cmd_config_migrate),
    code!("hermes_cli.config:_cmd_config_check", cmd_config_check),
    code!("hermes_cli.config:_cmd_config_show", cmd_config_show),
    code!("hermes_cli.config:<lambda>:3340", lambda),
    code!("hermes_cli.config:<lambda>:3341", lambda_2),
    code!("hermes_cli.config:<lambda>:3342", lambda_3),
    code!("hermes_cli.config:<lambda>:3346", lambda_4),
    code!("hermes_cli.config:<lambda>:3347", lambda_5),
    code!("hermes_cli.config:config_command", config_command),
    code!("hermes_cli.config:_is_plugin_dir_name", is_plugin_dir_name),
    code!(
        "hermes_cli.config:platform_manifest_secret_envs",
        platform_manifest_secret_envs
    ),
    code!(
        "hermes_cli.config:platform_manifest_secret_scan",
        platform_manifest_secret_scan
    ),
    code!(
        "hermes_cli.config:_inject_platform_plugin_env_vars",
        inject_platform_plugin_env_vars
    ),
    code!("hermes_cli.config:_manifest_env_info", manifest_env_info),
    code!("hermes_cli.config:__getattr__", getattr),
];
