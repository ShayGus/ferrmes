//! `hermes_cli.resource_limits` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.resource_limits:_runtime_int`
fn runtime_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        let key = locals.take("key");
        let default = locals.take("default");
        if config.is_none() {
            let mut done_1 = block(async {
                let load_config_readonly = world
                    .look_up("hermes_cli.config:load_config_readonly")
                    .await?;
                config = world
                    .call(&load_config_readonly, "__call__", Args::default())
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
                                &world.look_up("hermes_cli.resource_limits:logger").await?,
                                "debug",
                                Args::new([
                                    text("Could not load config for runtime.%s"),
                                    key.clone(),
                                ])
                                .with("exc_info", error_2.clone()),
                            )
                            .await?;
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
        }
        if !(world
            .is_instance(
                &config,
                &world.look_up("hermes_cli.resource_limits:Mapping").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let runtime = world
            .call(
                &config,
                "get",
                Args::new([
                    text("runtime"),
                    world.look_up("hermes_cli.resource_limits:_MISSING").await?,
                ]),
            )
            .await?;
        if is_same(
            &runtime,
            &world.look_up("hermes_cli.resource_limits:_MISSING").await?,
        ) {
            return Ok(default.clone());
        }
        if !(world
            .is_instance(
                &runtime,
                &world.look_up("hermes_cli.resource_limits:Mapping").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let runtimesection = world
            .look_up("hermes_cli.config_schema:RuntimeSection")
            .await?;
        let parsed = call(
            world,
            "builtins:getattr",
            Args::new([
                world
                    .call(&runtimesection, "parse", Args::new([runtime.clone()]))
                    .await?,
                key.clone(),
            ]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&parsed, &world.name("builtins:int")?)
                .await?
                && (ordered(world, &parsed, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                parsed.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.resource_limits:configured_nofile_soft_limit`
fn configured_nofile_soft_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "hermes_cli.resource_limits:_runtime_int",
            Args::new([
                config.clone(),
                text("nofile_soft_limit"),
                world
                    .look_up("hermes_cli.resource_limits:DEFAULT_NOFILE_SOFT_LIMIT")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.resource_limits:configured_disk_reserve_mb`
fn configured_disk_reserve_mb(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let config = world
            .call(
                &load_user_config_effective,
                "__call__",
                Args::new([op(
                    world,
                    Op::Div,
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    &text("config.yaml"),
                )
                .await?]),
            )
            .await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.resource_limits:_runtime_int",
                Args::new([
                    config.clone(),
                    text("disk_reserve_mb"),
                    item(
                        world,
                        &item(
                            world,
                            &world
                                .look_up("hermes_cli.resource_limits:DEFAULT_CONFIG")
                                .await?,
                            &text("runtime"),
                        )
                        .await?,
                        &text("disk_reserve_mb"),
                    )
                    .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `hermes_cli.resource_limits:apply_nofile_soft_limit`
fn apply_nofile_soft_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if world.look_up("resource").await?.is_none() {
            return Ok(Val::Bool(false));
        }
        let target = call(
            world,
            "hermes_cli.resource_limits:configured_nofile_soft_limit",
            Args::new([config.clone()]),
        )
        .await?;
        if target.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let nofile = world.look_up("resource:RLIMIT_NOFILE").await?;
            let [part_2, part_3] = unpack(
                world,
                &call(world, "resource:getrlimit", Args::new([nofile.clone()])).await?,
            )
            .await?;
            let current_soft = part_2;
            let current_hard = part_3;
            let infinity = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.look_up("resource").await?,
                    text("RLIM_INFINITY"),
                    call(world, "builtins:object", Args::default()).await?,
                ]),
            )
            .await?;
            if (equal(world, &current_soft, &infinity).await?)
                || (ordered(world, &current_soft, &target, std::cmp::Ordering::is_ge).await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let new_soft = if equal(world, &current_hard, &infinity).await? {
                target.clone()
            } else {
                call(
                    world,
                    "builtins:min",
                    Args::new([target.clone(), current_hard.clone()]),
                )
                .await?
            };
            if ordered(world, &new_soft, &current_soft, std::cmp::Ordering::is_le).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            call(
                world,
                "resource:setrlimit",
                Args::new([
                    nofile.clone(),
                    Val::tuple([new_soft.clone(), current_hard.clone()]),
                ]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.resource_limits:logger").await?,
                            "debug",
                            Args::new([text("Could not raise RLIMIT_NOFILE soft limit")])
                                .with("exc_info", error_4.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.resource_limits:glibc_malloc`
fn glibc_malloc(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut libc = Val::None;
        let mut done_1 = block(async {
            libc = call(world, "ctypes:CDLL", Args::new([Val::None])).await?;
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
                    world.name("builtins:TypeError")?,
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
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([libc.clone(), text("gnu_get_libc_version")]),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([libc.clone(), text("mallopt")]),
                        )
                        .await?,
                    )
                    .await?
            {
                libc.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.resource_limits:_arena_max_setting`
fn arena_max_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&env, "get", Args::new([text("GLIBC_TUNABLES"), text("")]))
                        .await?,
                    "split",
                    Args::new([text(":")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&item_, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let name = part_3;
            let sep = part_4;
            let value = part_5;
            if world.is_true(&sep).await?
                && (equal(world, &name, &text("glibc.malloc.arena_max")).await?)
            {
                return Ok(value.clone());
            }
        }
        world
            .call(&env, "get", Args::new([text("MALLOC_ARENA_MAX")]))
            .await
    })
}

/// `hermes_cli.resource_limits:_launch_environ`
fn launch_environ(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = world
                .call(
                    &call(
                        world,
                        "builtins:open",
                        Args::new([text("/proc/self/environ"), text("rb")]),
                    )
                    .await?,
                    "read",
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
        let entries = world
            .iterator(&list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(&raw, "split", Args::new([Val::from(vec![0])]))
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let entry = thing_5;
                    if !world.is_true(&entry).await? {
                        continue;
                    }
                    all_3.push(
                        world
                            .call(
                                &call(world, "os:fsdecode", Args::new([entry.clone()])).await?,
                                "partition",
                                Args::new([text("=")]),
                            )
                            .await?,
                    );
                }
                all_3
            }))
            .await?;
        Ok({
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(world, &entries).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
                let name = part_9;
                let sep = part_10;
                let value = part_11;
                if !world.is_true(&sep).await? {
                    continue;
                }
                new_6.put(name.clone(), value.clone());
            }
            new_6.done()
        })
    })
}

/// `hermes_cli.resource_limits:_positive_c_int`
fn positive_c_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut number = Val::None;
        let mut done_1 = block(async {
            number = call(
                world,
                "builtins:int",
                Args::new([world.call(&value, "strip", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
            if 'compare: {
                let side_5 = Val::Int(0);
                let side_3 = number.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_4 = op(
                    world,
                    Op::Sub,
                    &op(world, Op::Pow, &Val::Int(2), &Val::Int(31)).await?,
                    &Val::Int(1),
                )
                .await?;
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            } {
                number.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.resource_limits:apply_malloc_arena_max`
fn apply_malloc_arena_max(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let libc = call(
            world,
            "hermes_cli.resource_limits:glibc_malloc",
            Args::default(),
        )
        .await?;
        if libc.is_none() {
            return Ok(Val::Bool(false));
        }
        let current = call(
            world,
            "hermes_cli.resource_limits:_arena_max_setting",
            Args::new([world.look_up("os:environ").await?]),
        )
        .await?;
        let launch_env = call(
            world,
            "hermes_cli.resource_limits:_launch_environ",
            Args::default(),
        )
        .await?;
        let launched = if launch_env.is_none() {
            current.clone()
        } else {
            call(
                world,
                "hermes_cli.resource_limits:_arena_max_setting",
                Args::new([launch_env.clone()]),
            )
            .await?
        };
        if !launched.is_none()
            && (contains(world, &Val::tuple([Val::None, launched.clone()]), &current).await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut target = Val::None;
        if !current.is_none() {
            target = call(
                world,
                "hermes_cli.resource_limits:_positive_c_int",
                Args::new([current.clone()]),
            )
            .await?;
        } else {
            target = call(
                world,
                "hermes_cli.resource_limits:_runtime_int",
                Args::new([
                    config.clone(),
                    text("malloc_arena_max"),
                    world
                        .look_up("hermes_cli.resource_limits:DEFAULT_MALLOC_ARENA_MAX")
                        .await?,
                ]),
            )
            .await?;
            target = if !target.is_none()
                && (ordered(
                    world,
                    &target,
                    &op(
                        world,
                        Op::Sub,
                        &op(world, Op::Pow, &Val::Int(2), &Val::Int(31)).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                target.clone()
            } else {
                Val::None
            };
        }
        if target.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &libc,
                            "mallopt",
                            Args::new([
                                world
                                    .look_up("hermes_cli.resource_limits:_M_ARENA_MAX")
                                    .await?,
                                target.clone(),
                            ]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.resource_limits:logger").await?,
                            "debug",
                            Args::new([text("Could not cap malloc arenas")])
                                .with("exc_info", error_2.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.resource_limits:server_process_argv`
fn server_process_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let command_argv = world.look_up("hermes_cli._parser:command_argv").await?;
        let args_ = world
            .call(&command_argv, "__call__", Args::new([argv.clone()]))
            .await?;
        if !world.is_true(&args_).await? {
            return Ok(Val::Bool(false));
        }
        if contains(
            world,
            &Val::tuple([text("serve"), text("dashboard")]),
            &item(world, &args_, &Val::Int(0)).await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_3 = Val::Bool(
                equal(
                    world,
                    &item(world, &args_, &Val::Int(0)).await?,
                    &text("gateway"),
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        equal(
                            world,
                            &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                equal(
                                    world,
                                    &item(world, &args_, &Val::Int(1)).await?,
                                    &text("run"),
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                world
                                    .call(
                                        &item(world, &args_, &Val::Int(1)).await?,
                                        "startswith",
                                        Args::new([text("-")]),
                                    )
                                    .await?
                            }
                        }
                    }
                }
            } else {
                first_3
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.resource_limits:_runtime_int", runtime_int),
    code!(
        "hermes_cli.resource_limits:configured_nofile_soft_limit",
        configured_nofile_soft_limit
    ),
    code!(
        "hermes_cli.resource_limits:configured_disk_reserve_mb",
        configured_disk_reserve_mb
    ),
    code!(
        "hermes_cli.resource_limits:apply_nofile_soft_limit",
        apply_nofile_soft_limit
    ),
    code!("hermes_cli.resource_limits:glibc_malloc", glibc_malloc),
    code!(
        "hermes_cli.resource_limits:_arena_max_setting",
        arena_max_setting
    ),
    code!("hermes_cli.resource_limits:_launch_environ", launch_environ),
    code!("hermes_cli.resource_limits:_positive_c_int", positive_c_int),
    code!(
        "hermes_cli.resource_limits:apply_malloc_arena_max",
        apply_malloc_arena_max
    ),
    code!(
        "hermes_cli.resource_limits:server_process_argv",
        server_process_argv
    ),
];
