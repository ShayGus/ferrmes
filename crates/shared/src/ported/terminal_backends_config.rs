//! `terminal_backends.config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.config:_quiet`
fn quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let args_ = locals.take("args");
        let exc = locals.take("exc");
        let level = locals.take("level");
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &exc).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("terminal_backends.config:logger").await?,
                            "log",
                            Args::new([level.clone(), label.clone()])
                                .all(&args_, world)
                                .await?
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

/// `terminal_backends.config:_parse_env_var`
fn parse_env_var(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let default = locals.take("default");
        let converter = locals.take("converter");
        let type_label = locals.take("type_label");
        let raw = if world
            .is_true(
                &world
                    .call(&name, "startswith", Args::new([text("TERMINAL_")]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "terminal_backends.config:_tenv",
                Args::new([name.clone(), default.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "os:getenv",
                Args::new([name.clone(), default.clone()]),
            )
            .await?
        };
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&converter, "__call__", Args::new([raw.clone()]))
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
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Invalid value for ");
                                shown_3 += &shown(world, &name, ' ', "").await?;
                                shown_3.push_str(": ");
                                shown_3 += &shown(world, &raw, 'r', "").await?;
                                shown_3.push_str(" (expected ");
                                shown_3 += &shown(world, &type_label, ' ', "").await?;
                                shown_3
                                    .push_str("). Check ~/.hermes/.env or environment variables.");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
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

/// `terminal_backends.config:home_profile_name`
fn home_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let home = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
            let key = Val::tuple([
                call(world, "builtins:str", Args::new([home.clone()])).await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ]);
            let mut cached = Val::None;
            if !{
                cached = world
                    .call(
                        &world
                            .look_up("terminal_backends.config:_HOME_PROFILE_NAMES")
                            .await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?;
                cached.clone()
            }
            .is_none()
            {
                return Ok(Flow::Return(cached.clone()));
            }
            let name = {
                let first_2 = world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("default")
                }
            };
            if world
                .is_true(&world.call(&home, "exists", Args::default()).await?)
                .await?
            {
                let new_3 = name.clone();
                put_item(
                    world,
                    &world
                        .look_up("terminal_backends.config:_HOME_PROFILE_NAMES")
                        .await?,
                    &key,
                    new_3,
                )
                .await?;
            }
            return Ok(Flow::Return(name.clone()));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("default")));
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

/// `terminal_backends.config:profile_container_key`
fn profile_container_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        Ok(if equal(world, &profile, &text("default")).await? {
            text("default")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("profile:");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `terminal_backends.config:_safe_getcwd`
fn safe_getcwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "os:getcwd", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:PermissionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let first_3 = call(
                            world,
                            "terminal_backends.config:_tenv",
                            Args::new([text("TERMINAL_CWD")]),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            call(world, "posixpath:expanduser", Args::new([text("~")])).await?
                        }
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
        Ok(Val::None)
    })
}

/// `terminal_backends.config:_is_host_cwd`
fn is_host_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = world
                .call(
                    &path,
                    "startswith",
                    Args::new([world
                        .look_up("terminal_backends.config:_HOST_CWD_PREFIXES")
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("terminal_backends.config:_WINDOWS_DRIVE_RE")
                                .await?,
                            "match",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                )
                .await?
            }
        })
    })
}

/// `terminal_backends.config:_is_windows_drive_path`
fn is_windows_drive_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([path.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("terminal_backends.config:_WINDOWS_DRIVE_RE")
                                .await?,
                            "match",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.config:_host_path_key`
fn host_path_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut text_ = world
            .call(
                &{
                    let first_1 = path.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "replace",
                Args::new([text("\\"), text("/")]),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(world, &item(world, &text_, &Val::Int(1)).await?, &text(":")).await?)
        {
            text_ = op(
                world,
                Op::Add,
                &world
                    .call(
                        &item(world, &text_, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &item(
                    world,
                    &text_,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            text_ = world.call(&text_, "rstrip", Args::new([text("/")])).await?;
        }
        Ok(text_.clone())
    })
}

/// `terminal_backends.config:translate_mounted_host_path`
fn translate_mounted_host_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let host_root = locals.take("host_root");
        let container_root = locals.take("container_root");
        if !(world
            .is_instance(&path, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_instance(&host_root, &world.name("builtins:str")?)
                .await?)
            || !(world
                .is_instance(&container_root, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        if !world.is_true(&path).await?
            || !world.is_true(&host_root).await?
            || !world.is_true(&container_root).await?
        {
            return Ok(Val::None);
        }
        let key = call(
            world,
            "terminal_backends.config:_host_path_key",
            Args::new([path.clone()]),
        )
        .await?;
        let root = call(
            world,
            "terminal_backends.config:_host_path_key",
            Args::new([host_root.clone()]),
        )
        .await?;
        if !world.is_true(&key).await? || !world.is_true(&root).await? {
            return Ok(Val::None);
        }
        let mount = {
            let first_1 = world
                .call(&container_root, "rstrip", Args::new([text("/")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("/")
            }
        };
        if equal(world, &key, &root).await? {
            return Ok(mount.clone());
        }
        let prefix = if world
            .is_true(
                &world
                    .call(&root, "endswith", Args::new([text("/")]))
                    .await?,
            )
            .await?
        {
            root.clone()
        } else {
            op(world, Op::Add, &root, &text("/")).await?
        };
        if !(world
            .is_true(
                &world
                    .call(&key, "startswith", Args::new([prefix.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &mount, ' ', "").await?;
            shown_2.push_str("/");
            shown_2 += &shown(
                world,
                &item(
                    world,
                    &key,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `terminal_backends.config:cwd_follows_host_mount`
fn cwd_follows_host_mount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let mount = locals.take("mount");
        if !world.is_true(&mount).await?
            || !world.is_true(&cwd).await?
            || (equal(world, &cwd, &mount).await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.config:_is_unusable_container_cwd",
                    Args::new([cwd.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            (equal(world, &cwd, &text("/workspace")).await?)
                && (!equal(world, &mount, &text("/workspace")).await?),
        ))
    })
}

/// `terminal_backends.config:_plugin_registry_lookup`
fn plugin_registry_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_type = locals.take("env_type");
        let fn_name = locals.take("fn_name");
        let default = locals.take("default");
        let args_ = locals.take("args");
        if !world.is_true(&env_type).await?
            || (contains(
                world,
                &world
                    .look_up("terminal_backends.config:_BUILTIN_BACKENDS")
                    .await?,
                &env_type,
            )
            .await?)
        {
            return Ok(default.clone());
        }
        let mut done_1 = block(async {
            let reg = world.look_up("agent.terminal_env_registry").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([reg.clone(), fn_name.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::new([env_type.clone()]).all(&args_, world).await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `terminal_backends.config:_plugin_env_flag`
fn plugin_env_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_type = locals.take("env_type");
        let attr = locals.take("attr");
        let default = locals.take("default");
        call(
            world,
            "terminal_backends.config:_plugin_registry_lookup",
            Args::new([
                env_type.clone(),
                text("provider_flag"),
                default.clone(),
                attr.clone(),
                default.clone(),
            ]),
        )
        .await
    })
}

/// `terminal_backends.config:_is_container_backend`
fn is_container_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_type = locals.take("env_type");
        Ok({
            let first_1 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("terminal_backends.config:_CONTAINER_BACKENDS")
                        .await?,
                    &env_type,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "terminal_backends.config:_plugin_env_flag",
                    Args::new([env_type.clone(), text("is_container")]),
                )
                .await?
            }
        })
    })
}

/// `terminal_backends.config:_get_plugin_env_provider`
fn get_plugin_env_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_type = locals.take("env_type");
        call(
            world,
            "terminal_backends.config:_plugin_registry_lookup",
            Args::new([env_type.clone(), text("get_provider"), Val::None]),
        )
        .await
    })
}

/// `terminal_backends.config:plugin_sandbox_home`
fn plugin_sandbox_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let home = call(
            world,
            "builtins:getattr",
            Args::new([env.clone(), text("_hermes_sandbox_home"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&home, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&call(world, "posixpath:isabs", Args::new([home.clone()])).await?)
                    .await?
                && (!equal(world, &home, &text("/")).await?)
            {
                home.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `terminal_backends.config:_in_sandbox_home`
fn in_sandbox_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut cwd = locals.take("cwd");
        let env = locals.take("env");
        let mut home = call(
            world,
            "terminal_backends.config:plugin_sandbox_home",
            Args::new([env.clone()]),
        )
        .await?;
        if !world.is_true(&home).await?
            || !(world
                .is_instance(&cwd, &world.name("builtins:str")?)
                .await?)
            || !(world
                .is_true(&call(world, "posixpath:isabs", Args::new([cwd.clone()])).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "posixpath:normpath", Args::new([home.clone()])).await?,
                call(world, "posixpath:normpath", Args::new([cwd.clone()])).await?,
            ]),
        )
        .await?;
        home = part_1;
        cwd = part_2;
        Ok({
            let first_3 = Val::Bool(equal(world, &cwd, &home).await?);
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &cwd,
                        "startswith",
                        Args::new([op(world, Op::Add, &home, &text("/")).await?]),
                    )
                    .await?
            }
        })
    })
}

/// `terminal_backends.config:_launch_dirs`
fn launch_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let root = call(
            world,
            "posixpath:normpath",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &get_default_hermes_root,
                        "__call__",
                        Args::default().with("home", home.clone()),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([set(
                world,
                vec![
                    home.clone(),
                    root.clone(),
                    call(
                        world,
                        "posixpath:join",
                        Args::new([home.clone(), text("home")]),
                    )
                    .await?,
                    call(
                        world,
                        "posixpath:join",
                        Args::new([root.clone(), text("home")]),
                    )
                    .await?,
                    world
                        .call(&project_root_str, "__call__", Args::default())
                        .await?,
                ],
            )
            .await?]),
        )
        .await
    })
}

/// `terminal_backends.config:_is_container_launch_dir`
fn is_container_launch_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let get_platform_default_hermes_home = world
            .look_up("hermes_constants:_get_platform_default_hermes_home")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let is_container = world.look_up("hermes_constants:is_container").await?;
        if !(world
            .is_true(
                &world
                    .call(&is_container, "__call__", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let home = call(
            world,
            "posixpath:normpath",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::Bool(
            contains(
                world,
                &call(
                    world,
                    "terminal_backends.config:_launch_dirs",
                    Args::new([
                        home.clone(),
                        call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &get_platform_default_hermes_home,
                                    "__call__",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &call(world, "posixpath:normpath", Args::new([path.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `terminal_backends.config:coerce_ssh_remote_cwd`
fn coerce_ssh_remote_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let env_type = locals.take("env_type");
        if !(world
            .is_instance(&cwd, &world.name("builtins:str")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = env_type.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("ssh"),
            )
            .await?)
        {
            return Ok(cwd.clone());
        }
        let text_ = world.call(&cwd, "strip", Args::default()).await?;
        if !world.is_true(&text_).await?
            || world
                .is_true(
                    &world
                        .call(&text_, "startswith", Args::new([text("~")]))
                        .await?,
                )
                .await?
        {
            return Ok({
                let first_2 = text_.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("~")
                }
            });
        }
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([text_.clone()])).await?)
            .await?)
        {
            return Ok(text_.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.config:_is_container_launch_dir",
                    Args::new([text_.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("~"));
        }
        let get_real_home = world.look_up("hermes_constants:get_real_home").await?;
        let get_subprocess_home = world
            .look_up("hermes_constants:get_subprocess_home")
            .await?;
        let home = world
            .call(&get_subprocess_home, "__call__", Args::default())
            .await?;
        if !world.is_true(&home).await?
            || (equal(
                world,
                &call(world, "posixpath:normpath", Args::new([home.clone()])).await?,
                &call(
                    world,
                    "posixpath:normpath",
                    Args::new([world
                        .call(&get_real_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text_.clone());
        }
        let rel = call(
            world,
            "posixpath:relpath",
            Args::new([
                call(world, "posixpath:normpath", Args::new([text_.clone()])).await?,
                call(world, "posixpath:normpath", Args::new([home.clone()])).await?,
            ]),
        )
        .await?;
        if equal(world, &rel, &text(".")).await? {
            return Ok(text("~"));
        }
        Ok(
            if (equal(world, &rel, &text("..")).await?)
                || world
                    .is_true(
                        &world
                            .call(&rel, "startswith", Args::new([text("../")]))
                            .await?,
                    )
                    .await?
            {
                text_.clone()
            } else {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("~/");
                    shown_3 += &shown(world, &rel, ' ', "").await?;
                    Val::from(shown_3)
                }
            },
        )
    })
}

/// `terminal_backends.config:_is_mounted_host_cwd`
fn is_mounted_host_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let mounted_host = locals.take("mounted_host");
        if !world.is_true(&cwd).await?
            || !(world
                .is_instance(&mounted_host, &world.name("builtins:str")?)
                .await?)
            || !world.is_true(&mounted_host).await?
        {
            return Ok(Val::Bool(false));
        }
        let mut left = Val::None;
        let mut right = Val::None;
        let mut done_1 = block(async {
            left = call(
                world,
                "posixpath:normpath",
                Args::new([call(
                    world,
                    "posixpath:abspath",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([cwd.clone()])).await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            right = call(
                world,
                "posixpath:normpath",
                Args::new([call(
                    world,
                    "posixpath:abspath",
                    Args::new([call(
                        world,
                        "posixpath:expanduser",
                        Args::new([mounted_host.clone()]),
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
        Ok(Val::Bool(equal(world, &left, &right).await?))
    })
}

/// `terminal_backends.config:_is_unusable_container_cwd`
fn is_unusable_container_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let mounted_host = locals.take("mounted_host");
        if !world.is_true(&cwd).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.config:_is_mounted_host_cwd",
                    Args::new([cwd.clone(), mounted_host.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_1 = call(
                world,
                "terminal_backends.config:_is_host_cwd",
                Args::new([cwd.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    !(world
                        .is_true(&call(world, "posixpath:isabs", Args::new([cwd.clone()])).await?)
                        .await?),
                )
            }
        })
    })
}

/// `terminal_backends.config:_tenv`
fn tenv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let default = locals.take("default");
        let terminal_env = world
            .look_up("terminal_backends.terminal_scope:terminal_env")
            .await?;
        world
            .call(
                &terminal_env,
                "__call__",
                Args::new([name.clone(), default.clone()]),
            )
            .await
    })
}

/// `terminal_backends.config:_tenv_bool`
fn tenv_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let default = locals.take("default");
        Ok(Val::Bool(
            contains(
                world,
                &set(world, vec![text("true"), text("1"), text("yes")]).await?,
                &world
                    .call(
                        &call(
                            world,
                            "terminal_backends.config:_tenv",
                            Args::new([name.clone(), default.clone()]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("terminal_backends.config:_quiet", quiet),
    code!("terminal_backends.config:_parse_env_var", parse_env_var),
    code!(
        "terminal_backends.config:home_profile_name",
        home_profile_name
    ),
    code!(
        "terminal_backends.config:profile_container_key",
        profile_container_key
    ),
    code!("terminal_backends.config:_safe_getcwd", safe_getcwd),
    code!("terminal_backends.config:_is_host_cwd", is_host_cwd),
    code!(
        "terminal_backends.config:_is_windows_drive_path",
        is_windows_drive_path
    ),
    code!("terminal_backends.config:_host_path_key", host_path_key),
    code!(
        "terminal_backends.config:translate_mounted_host_path",
        translate_mounted_host_path
    ),
    code!(
        "terminal_backends.config:cwd_follows_host_mount",
        cwd_follows_host_mount
    ),
    code!(
        "terminal_backends.config:_plugin_registry_lookup",
        plugin_registry_lookup
    ),
    code!("terminal_backends.config:_plugin_env_flag", plugin_env_flag),
    code!(
        "terminal_backends.config:_is_container_backend",
        is_container_backend
    ),
    code!(
        "terminal_backends.config:_get_plugin_env_provider",
        get_plugin_env_provider
    ),
    code!(
        "terminal_backends.config:plugin_sandbox_home",
        plugin_sandbox_home
    ),
    code!("terminal_backends.config:_in_sandbox_home", in_sandbox_home),
    code!("terminal_backends.config:_launch_dirs", launch_dirs),
    code!(
        "terminal_backends.config:_is_container_launch_dir",
        is_container_launch_dir
    ),
    code!(
        "terminal_backends.config:coerce_ssh_remote_cwd",
        coerce_ssh_remote_cwd
    ),
    code!(
        "terminal_backends.config:_is_mounted_host_cwd",
        is_mounted_host_cwd
    ),
    code!(
        "terminal_backends.config:_is_unusable_container_cwd",
        is_unusable_container_cwd
    ),
    code!("terminal_backends.config:_tenv", tenv),
    code!("terminal_backends.config:_tenv_bool", tenv_bool),
];
