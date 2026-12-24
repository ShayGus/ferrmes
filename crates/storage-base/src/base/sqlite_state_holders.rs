//! `persistence.sqlite._state.holders` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.holders:_read_proc_argv`
fn read_proc_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let mut raw = Val::None;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("/proc/");
                        shown_4 += &shown(world, &pid, ' ', "").await?;
                        shown_4.push_str("/cmdline");
                        Val::from(shown_4)
                    },
                    text("rb"),
                ]),
            )
            .await?;
            let entered_5 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_5;
                raw = world.call(&handle, "read", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            if !world.is_true(&raw).await? {
                return Ok(Flow::Return(Val::None));
            }
            let argv = world
                .call(
                    &world
                        .call(&raw, "decode", Args::new([text("utf-8"), text("replace")]))
                        .await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?;
            if equal(world, &item(world, &argv, &Val::Int(-1)).await?, &text("")).await? {
                world.call(&argv, "pop", Args::default()).await?;
            }
            return Ok(Flow::Return({
                let first_6 = argv.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::None
                }
            }));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.holders:describe_holder_pid`
fn describe_holder_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut argv = call(
            world,
            "persistence.sqlite._state.holders:_read_proc_argv",
            Args::new([pid.clone()]),
        )
        .await?;
        if argv.is_none()
            && (!world
                .look_up("persistence.sqlite._state.holders:psutil")
                .await?
                .is_none())
        {
            let mut done_1 = block(async {
                argv = {
                    let first_2 = world
                        .call(
                            &world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.holders:psutil")
                                        .await?,
                                    "Process",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                            "cmdline",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        argv = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        let who = if world.is_true(&argv).await? {
            item(
                world,
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world
                            .call(
                                &world
                                    .call(
                                        &text(" "),
                                        "join",
                                        Args::new([list({
                                            let mut all_4 = Vec::new();
                                            all_4.push(
                                                call(
                                                    world,
                                                    "posixpath:basename",
                                                    Args::new([
                                                        item(world, &argv, &Val::Int(0)).await?
                                                    ]),
                                                )
                                                .await?,
                                            );
                                            all_4.extend(
                                                world
                                                    .items(
                                                        &item(
                                                            world,
                                                            &argv,
                                                            &slice(
                                                                world,
                                                                Val::Int(1),
                                                                Val::None,
                                                                Val::None,
                                                            )
                                                            .await?,
                                                        )
                                                        .await?,
                                                    )
                                                    .await?,
                                            );
                                            all_4
                                        })]),
                                    )
                                    .await?,
                                "split",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                &slice(world, Val::None, Val::Int(80), Val::None).await?,
            )
            .await?
        } else {
            text("command line unavailable")
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("PID ");
            shown_5 += &shown(world, &pid, ' ', "").await?;
            shown_5.push_str(" (");
            shown_5 += &shown(world, &who, ' ', "").await?;
            shown_5.push_str(")");
            Val::from(shown_5)
        })
    })
}

/// `persistence.sqlite._state.holders:_looks_like_python_executable`
fn looks_like_python_executable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let program = locals.take("program");
        let name = world
            .call(
                &world
                    .call(
                        &call(world, "posixpath:basename", Args::new([program.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "removesuffix",
                Args::new([text(".exe")]),
            )
            .await?;
        let mut suffix = Val::None;
        let mut each_1 = Each::of(world, &Val::tuple([text("python"), text("pypy")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prefix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&name, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                suffix = item(
                    world,
                    &name,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                return Ok({
                    let first_7 = Val::Bool(!world.is_true(&suffix).await?);
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::Bool({
                            let mut found_3 = true;
                            let mut each_5 = Each::of(world, &suffix).await?;
                            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                                let char = thing_6;
                                if !(world
                                    .is_true(&world.call(&char, "isdigit", Args::default()).await?)
                                    .await?
                                    || (equal(world, &char, &text(".")).await?))
                                {
                                    found_3 = false;
                                    break 'search_4;
                                }
                            }
                            found_3
                        })
                    }
                });
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite._state.holders:_python_execution_target`
fn python_execution_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let mut index = Val::Int(1);
        let mut options = Val::None;
        let mut option_index = Val::None;
        let mut consumed_next = Val::None;
        let mut option = Val::None;
        let mut attached = Val::None;
        while ordered(
            world,
            &index,
            &call(world, "builtins:len", Args::new([argv.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let arg = item(world, &argv, &index).await?;
            if equal(world, &arg, &text("--")).await? {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                return Ok(
                    if ordered(
                        world,
                        &index,
                        &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        Val::tuple([text("script"), item(world, &argv, &index).await?])
                    } else {
                        Val::None
                    },
                );
            }
            if contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.holders:_PYTHON_LONG_OPTIONS_WITH_OPERANDS")
                    .await?,
                &arg,
            )
            .await?
            {
                index = change(world, Op::Add, &index, &Val::Int(2)).await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &arg,
                            "startswith",
                            Args::new([text("--check-hash-based-pycs=")]),
                        )
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(&arg, "startswith", Args::new([text("--jit=")]))
                            .await?,
                    )
                    .await?
            {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&arg, "startswith", Args::new([text("--")]))
                        .await?,
                )
                .await?
            {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&arg, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?
                && (!equal(world, &arg, &text("-")).await?)
            {
                options = item(
                    world,
                    &arg,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
                option_index = Val::Int(0);
                consumed_next = Val::Bool(false);
                while ordered(
                    world,
                    &option_index,
                    &call(world, "builtins:len", Args::new([options.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    option = item(world, &options, &option_index).await?;
                    attached = item(
                        world,
                        &options,
                        &slice(
                            world,
                            op(world, Op::Add, &option_index, &Val::Int(1)).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                    if equal(world, &option, &text("c")).await? {
                        return Ok(Val::None);
                    }
                    if equal(world, &option, &text("m")).await? {
                        if world.is_true(&attached).await? {
                            return Ok(Val::tuple([text("module"), attached.clone()]));
                        }
                        index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                        return Ok(
                            if ordered(
                                world,
                                &index,
                                &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?
                            {
                                Val::tuple([text("module"), item(world, &argv, &index).await?])
                            } else {
                                Val::None
                            },
                        );
                    }
                    if contains(world, &world.look_up("persistence.sqlite._state.holders:_PYTHON_SHORT_OPTIONS_WITH_OPERANDS").await?, &option).await? {
consumed_next = Val::Bool(!world.is_true(&attached).await?);
break;
}
                    option_index = change(world, Op::Add, &option_index, &Val::Int(1)).await?;
                }
                index = change(
                    world,
                    Op::Add,
                    &index,
                    &if world.is_true(&consumed_next).await? {
                        Val::Int(2)
                    } else {
                        Val::Int(1)
                    },
                )
                .await?;
                continue;
            }
            return Ok(Val::tuple([text("script"), arg.clone()]));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.holders:_looks_like_hermes`
fn looks_like_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        if !world.is_true(&argv).await? {
            return Ok(Val::Bool(false));
        }
        let program = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "posixpath:basename",
                            Args::new([item(world, &argv, &Val::Int(0)).await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                "removesuffix",
                Args::new([text(".exe")]),
            )
            .await?;
        if contains(
            world,
            &world
                .look_up("persistence.sqlite._state.holders:_HERMES_EXECUTABLES")
                .await?,
            &program,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.holders:_looks_like_python_executable",
                    Args::new([program.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let target = call(
            world,
            "persistence.sqlite._state.holders:_python_execution_target",
            Args::new([argv.clone()]),
        )
        .await?;
        if target.is_none() {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(world, &target).await?;
        let kind = part_1;
        let value = part_2;
        let normalized = world
            .call(
                &world.call(&value, "lower", Args::default()).await?,
                "replace",
                Args::new([text("\\"), text("/")]),
            )
            .await?;
        if equal(world, &kind, &text("module")).await? {
            return Ok(Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.holders:_HERMES_PYTHON_MODULES")
                        .await?,
                    &normalized,
                )
                .await?,
            ));
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite._state.holders:_HERMES_PYTHON_SCRIPTS")
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let script = thing_6;
                if (equal(world, &normalized, &script).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &normalized,
                                    "endswith",
                                    Args::new([{
                                        let mut shown_7 = String::new();
                                        shown_7.push_str("/");
                                        shown_7 += &shown(world, &script, ' ', "").await?;
                                        Val::from(shown_7)
                                    }]),
                                )
                                .await?,
                        )
                        .await?
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `persistence.sqlite._state.holders:canonical_sqlite_path`
fn canonical_sqlite_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "posixpath:abspath",
                Args::new([world
                    .call(&path, "removesuffix", Args::new([text(" (deleted)")]))
                    .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.holders:_norm_path`
fn norm_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(world, "posixpath:normpath", Args::new([value.clone()])).await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.holders:_argv_flag_value`
fn argv_flag_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let flags = locals.take("flags");
        let mut value = Val::None;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                Val::Int(0),
                call(world, "builtins:len", Args::new([argv.clone()])).await?,
            ]),
        )
        .await?;
        let mut index = part_1;
        let count = part_2;
        let mut flag = Val::None;
        while ordered(world, &index, &count, std::cmp::Ordering::is_lt).await? {
            let token = item(world, &argv, &index).await?;
            if world
                .is_instance(&token, &world.name("builtins:str")?)
                .await?
            {
                if (contains(world, &flags, &token).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &index, &Val::Int(1)).await?,
                        &count,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    && world
                        .is_instance(
                            &item(
                                world,
                                &argv,
                                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                            )
                            .await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                {
                    value = item(
                        world,
                        &argv,
                        &op(world, Op::Add, &index, &Val::Int(1)).await?,
                    )
                    .await?;
                    index = change(world, Op::Add, &index, &Val::Int(2)).await?;
                    continue;
                }
                let mut each_3 = Each::of(world, &flags).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    flag = thing_4;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &token,
                                    "startswith",
                                    Args::new([op(world, Op::Add, &flag, &text("=")).await?]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        value = item(
                            world,
                            &token,
                            &slice(
                                world,
                                op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:len", Args::new([flag.clone()])).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?;
                        break;
                    }
                }
            }
            index = change(world, Op::Add, &index, &Val::Int(1)).await?;
        }
        Ok(value.clone())
    })
}

/// `persistence.sqlite._state.holders:_argv_env_home`
fn argv_env_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([call(world, "builtins:list", Args::new([argv.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let token = thing_2;
            if world
                .is_instance(&token, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&token, "startswith", Args::new([text("HERMES_HOME=")]))
                            .await?,
                    )
                    .await?
            {
                return item(
                    world,
                    &token,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([text("HERMES_HOME=")])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.holders:_store_install_layout`
fn store_install_layout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this_home = locals.take("this_home");
        let mut done_1 = block(async {
            let named_profile_home = world.look_up("hermes_constants:named_profile_home").await?;
            let profile_home = world
                .call(
                    &named_profile_home,
                    "__call__",
                    Args::new([this_home.clone()]),
                )
                .await?;
            if !profile_home.is_none() {
                return Ok(Flow::Return(Val::tuple([
                    call(
                        world,
                        "posixpath:abspath",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&profile_home, "parent.parent").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    world.get(&profile_home, "name").await?,
                ])));
            }
            if equal(
                world,
                &call(world, "posixpath:basename", Args::new([this_home.clone()])).await?,
                &text(".hermes"),
            )
            .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    call(world, "posixpath:abspath", Args::new([this_home.clone()])).await?,
                    Val::None,
                ])));
            }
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
                                .look_up("persistence.sqlite._state.holders:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Could not classify the install layout of %s"),
                                this_home.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `persistence.sqlite._state.holders:_names_other_profile`
fn names_other_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let install_root = locals.take("install_root");
        let our_profile = locals.take("our_profile");
        if install_root.is_none() {
            return Ok(Val::Bool(false));
        }
        let prefix = op(
            world,
            Op::Add,
            &call(
                world,
                "persistence.sqlite._state.holders:_norm_path",
                Args::new([call(
                    world,
                    "posixpath:join",
                    Args::new([install_root.clone(), text("profiles")]),
                )
                .await?]),
            )
            .await?,
            &world.look_up("os:sep").await?,
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&normalized, "startswith", Args::new([prefix.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let name = item(
            world,
            &world
                .call(
                    &item(
                        world,
                        &normalized,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    "split",
                    Args::new([world.look_up("os:sep").await?, Val::Int(1)]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([name.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !equal(
                        world,
                        &name,
                        &if world.is_true(&our_profile).await? {
                            call(
                                world,
                                "posixpath:normcase",
                                Args::new([our_profile.clone()]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite._state.holders:_argv_home_selection`
fn argv_home_selection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let this_home = locals.take("this_home");
        let install_root = locals.take("install_root");
        let our_profile = locals.take("our_profile");
        let home_value = {
            let first_1 = call(
                world,
                "persistence.sqlite._state.holders:_argv_flag_value",
                Args::new([
                    argv.clone(),
                    world
                        .look_up("persistence.sqlite._state.holders:_HOME_FLAGS")
                        .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite._state.holders:_argv_env_home",
                    Args::new([argv.clone()]),
                )
                .await?
            }
        };
        if world.is_true(&home_value).await? {
            return Ok(
                if equal(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._state.holders:_norm_path",
                        Args::new([home_value.clone()]),
                    )
                    .await?,
                    &call(
                        world,
                        "persistence.sqlite._state.holders:_norm_path",
                        Args::new([this_home.clone()]),
                    )
                    .await?,
                )
                .await?
                {
                    text("ours")
                } else {
                    text("other")
                },
            );
        }
        let profile_value = call(
            world,
            "persistence.sqlite._state.holders:_argv_flag_value",
            Args::new([
                argv.clone(),
                world
                    .look_up("persistence.sqlite._state.holders:_PROFILE_FLAGS")
                    .await?,
            ]),
        )
        .await?;
        if world.is_true(&profile_value).await? {
            if !our_profile.is_none() {
                return Ok(if equal(world, &profile_value, &our_profile).await? {
                    text("ours")
                } else {
                    text("other")
                });
            }
            return Ok(
                if !install_root.is_none()
                    && (equal(world, &profile_value, &text("default")).await?)
                {
                    text("ours")
                } else {
                    text("other")
                },
            );
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.holders:_argv_path_tokens`
fn argv_path_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let tokens = list(vec![]);
        let mut path_token = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let token = part_4;
            if !(world
                .is_instance(&token, &world.name("builtins:str")?)
                .await?)
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&token, "startswith", Args::new([text("/")]))
                        .await?,
                )
                .await?
            {
                path_token = token.clone();
            } else if world
                .is_true(
                    &world
                        .call(&token, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?
                && (contains(world, &token, &text("=")).await?)
            {
                value = item(
                    world,
                    &world
                        .call(&token, "split", Args::new([text("="), Val::Int(1)]))
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                path_token = if world
                    .is_true(
                        &world
                            .call(&value, "startswith", Args::new([text("/")]))
                            .await?,
                    )
                    .await?
                {
                    value.clone()
                } else {
                    Val::None
                };
            } else {
                path_token = Val::None;
            }
            if !path_token.is_none() {
                world
                    .call(
                        &tokens,
                        "append",
                        Args::new([Val::tuple([
                            index.clone(),
                            call(
                                world,
                                "persistence.sqlite._state.holders:_norm_path",
                                Args::new([path_token.clone()]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(tokens.clone())
    })
}

/// `persistence.sqlite._state.holders:_argv_scoped_to_other_home`
fn argv_scoped_to_other_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let db_path = locals.take("db_path");
        let db_path_str = call(
            world,
            "posixpath:abspath",
            Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
        )
        .await?;
        let this_home = call(world, "posixpath:dirname", Args::new([db_path_str.clone()])).await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite._state.holders:_store_install_layout",
                Args::new([this_home.clone()]),
            )
            .await?,
        )
        .await?;
        let install_root = part_1;
        let our_profile = part_2;
        let sidecars = set(world, {
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.holders:_sqlite_family",
                    Args::new([db_path_str.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let candidate = thing_5;
                all_3
                    .push(call(world, "posixpath:normcase", Args::new([candidate.clone()])).await?);
            }
            all_3
        })
        .await?;
        let this_home_norm =
            call(world, "posixpath:normcase", Args::new([this_home.clone()])).await?;
        let root_norm = if world.is_true(&install_root).await? {
            call(
                world,
                "posixpath:normcase",
                Args::new([install_root.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let path_tokens = call(
            world,
            "persistence.sqlite._state.holders:_argv_path_tokens",
            Args::new([argv.clone()]),
        )
        .await?;
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &path_tokens).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let _unused = part_10;
                let normalized_2 = part_11;
                if contains(world, &sidecars, &normalized_2).await? {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Ok(Val::Bool(false));
        }
        let selection = call(
            world,
            "persistence.sqlite._state.holders:_argv_home_selection",
            Args::new([
                argv.clone(),
                this_home.clone(),
                install_root.clone(),
                our_profile.clone(),
            ]),
        )
        .await?;
        if equal(world, &selection, &text("ours")).await? {
            return Ok(Val::Bool(false));
        }
        let argv0_locates_home = Val::Bool(!install_root.is_none());
        let mut other_home_seen = Val::Bool(equal(world, &selection, &text("other")).await?);
        let mut each_12 = Each::of(world, &path_tokens).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let [part_14, part_15] = unpack(world, &thing_13).await?;
            let index = part_14;
            let normalized = part_15;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._state.holders:_names_other_profile",
                        Args::new([
                            normalized.clone(),
                            install_root.clone(),
                            our_profile.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                other_home_seen = Val::Bool(true);
                continue;
            }
            if (equal(world, &normalized, &this_home_norm).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &normalized,
                                "startswith",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &this_home_norm,
                                    &world.look_up("os:sep").await?,
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(false));
            }
            if !root_norm.is_none()
                && ((equal(world, &normalized, &root_norm).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &normalized,
                                    "startswith",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &root_norm,
                                        &world.look_up("os:sep").await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                        )
                        .await?)
            {
                continue;
            }
            if (equal(world, &index, &Val::Int(0)).await?)
                && !world.is_true(&argv0_locates_home).await?
            {
                continue;
            }
            if (contains(world, &normalized, &text("/.hermes")).await?)
                || world
                    .is_true(
                        &world
                            .call(&normalized, "endswith", Args::new([text("/.hermes")]))
                            .await?,
                    )
                    .await?
                || (contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.holders:_STATE_DB_NAMES")
                        .await?,
                    &call(world, "posixpath:basename", Args::new([normalized.clone()])).await?,
                )
                .await?)
            {
                other_home_seen = Val::Bool(true);
            }
        }
        Ok(other_home_seen.clone())
    })
}

/// `persistence.sqlite._state.holders:_sqlite_family`
fn sqlite_family(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        Ok(Val::tuple([
            base.clone(),
            op(world, Op::Add, &base, &text("-wal")).await?,
            op(world, Op::Add, &base, &text("-shm")).await?,
        ]))
    })
}

/// `persistence.sqlite._state.holders:_windows_restart_manager_holders`
fn windows_restart_manager_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite._state.holders:_rm_ctypes",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let process_info = part_1;
        let argtypes = part_2;
        let api = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("rstrtmgr")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let mut each_3 = Each::of(
            world,
            &world.call(&argtypes, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let name = part_5;
            let types = part_6;
            let fn_ = call(
                world,
                "builtins:getattr",
                Args::new([api.clone(), name.clone()]),
            )
            .await?;
            world.set(&fn_, "argtypes", types.clone()).await?;
            world
                .set(&fn_, "restype", world.get(&wintypes, "DWORD").await?)
                .await?;
        }
        let [part_7, part_8, part_9, part_10] = unpack(
            world,
            &Val::tuple([
                world.get(&api, "RmStartSession").await?,
                world.get(&api, "RmRegisterResources").await?,
                world.get(&api, "RmGetList").await?,
                world.get(&api, "RmEndSession").await?,
            ]),
        )
        .await?;
        let start = part_7;
        let register = part_8;
        let get_list = part_9;
        let end = part_10;
        let db_abspath = call(
            world,
            "posixpath:abspath",
            Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
        )
        .await?;
        let resources = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.holders:_sqlite_family",
                    Args::new([db_abspath.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let path = thing_13;
                if !(world
                    .is_true(&call(world, "posixpath:exists", Args::new([path.clone()])).await?)
                    .await?)
                {
                    continue;
                }
                all_11.push(path.clone());
            }
            all_11
        });
        if !world.is_true(&resources).await? {
            return Ok(list(vec![]));
        }
        let session = world.call(&wintypes, "DWORD", Args::default()).await?;
        let key = world
            .call(
                &ctypes,
                "create_unicode_buffer",
                Args::new([world
                    .look_up("persistence.sqlite._state.holders:_RM_SESSION_KEY_LEN")
                    .await?]),
            )
            .await?;
        let mut rc = world
            .call(
                &start,
                "__call__",
                Args::new([
                    world
                        .call(&ctypes, "byref", Args::new([session.clone()]))
                        .await?,
                    Val::Int(0),
                    key.clone(),
                ]),
            )
            .await?;
        if world.is_true(&rc).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([rc.clone(), text("RmStartSession failed")]),
                )
                .await?,
            )
            .await);
        }
        let done_14 = block(async {
            let filenames = world
                .call(
                    &op(
                        world,
                        Op::Mul,
                        &world.get(&wintypes, "LPCWSTR").await?,
                        &call(world, "builtins:len", Args::new([resources.clone()])).await?,
                    )
                    .await?,
                    "__call__",
                    Args::default().all(&resources, world).await?,
                )
                .await?;
            rc = world
                .call(
                    &register,
                    "__call__",
                    Args::new([
                        session.clone(),
                        call(world, "builtins:len", Args::new([resources.clone()])).await?,
                        filenames.clone(),
                        Val::Int(0),
                        Val::None,
                        Val::Int(0),
                        Val::None,
                    ]),
                )
                .await?;
            if world.is_true(&rc).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([rc.clone(), text("RmRegisterResources failed")]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_15, part_16] = unpack(
                world,
                &Val::tuple([
                    world.call(&wintypes, "UINT", Args::default()).await?,
                    world.call(&wintypes, "DWORD", Args::default()).await?,
                ]),
            )
            .await?;
            let needed = part_15;
            let reasons = part_16;
            let mut own_pid = Val::None;
            let mut each_17 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(4)])).await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let _unused = thing_18;
                let apps = world
                    .call(
                        &op(
                            world,
                            Op::Mul,
                            &process_info,
                            &world.get(&needed, "value").await?,
                        )
                        .await?,
                        "__call__",
                        Args::default(),
                    )
                    .await?;
                let count = world
                    .call(
                        &wintypes,
                        "UINT",
                        Args::new([world.get(&needed, "value").await?]),
                    )
                    .await?;
                rc = world
                    .call(
                        &get_list,
                        "__call__",
                        Args::new([
                            session.clone(),
                            world
                                .call(&ctypes, "byref", Args::new([needed.clone()]))
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([count.clone()]))
                                .await?,
                            if world.is_true(&world.get(&needed, "value").await?).await? {
                                apps.clone()
                            } else {
                                Val::None
                            },
                            world
                                .call(&ctypes, "byref", Args::new([reasons.clone()]))
                                .await?,
                        ]),
                    )
                    .await?;
                if equal(world, &rc, &Val::Int(0)).await? {
                    own_pid = call(world, "os:getpid", Args::default()).await?;
                    return Ok(Flow::Return(list({
                        let mut all_19 = Vec::new();
                        let mut each_20 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:range",
                                Args::new([world.get(&count, "value").await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_21) = each_20.next(world).await? {
                            let index = thing_21;
                            if !(!equal(
                                world,
                                &call(
                                    world,
                                    "builtins:int",
                                    Args::new([world
                                        .get(&item(world, &apps, &index).await?, "process.pid")
                                        .await?]),
                                )
                                .await?,
                                &own_pid,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_19.push(Val::tuple([
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([world
                                        .get(&item(world, &apps, &index).await?, "process.pid")
                                        .await?]),
                                )
                                .await?,
                                db_abspath.clone(),
                            ]));
                        }
                        all_19
                    })));
                }
                if !equal(
                    world,
                    &rc,
                    &world
                        .look_up("persistence.sqlite._state.holders:_RM_ERROR_MORE_DATA")
                        .await?,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:OSError",
                            Args::new([rc.clone(), text("RmGetList failed")]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Restart Manager holder set kept changing")]),
                )
                .await?,
            )
            .await);
        })
        .await;
        block(async {
            world
                .call(&end, "__call__", Args::new([session.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_14? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.holders:foreign_state_db_holders`
fn foreign_state_db_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut exc = Val::None;
        if world
            .is_true(
                &world
                    .look_up("persistence.sqlite._state.holders:_IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite._state.holders:_windows_restart_manager_holders",
                        Args::new([db_path.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
world.call(&world.look_up("persistence.sqlite._state.holders:logger").await?, "warning", Args::new([text("Could not prove state.db has no Windows holders; deferring structural maintenance: %s"), exc.clone()])).await?;
return Ok(Flow::Return(list(vec![Val::tuple([Val::Int(-1), { let mut shown_3 = String::new();
shown_3.push_str("Windows Restart Manager scan failed: ");
shown_3 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_3) }])])));
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let db_path_str = call(
            world,
            "posixpath:realpath",
            Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
        )
        .await?;
        let watched = set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.holders:_sqlite_family",
                    Args::new([db_path_str.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let candidate_2 = thing_6;
                all_4.push(
                    call(
                        world,
                        "persistence.sqlite._state.holders:canonical_sqlite_path",
                        Args::new([candidate_2.clone()]),
                    )
                    .await?,
                );
            }
            all_4
        })
        .await?;
        let holders = list(vec![]);
        let watched_ids = call(world, "builtins:set", Args::default()).await?;
        let mut db_dev = Val::None;
        let mut stat_result = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite._state.holders:_sqlite_family",
                Args::new([db_path_str.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let candidate = thing_8;
            let mut done_9 = block(async {
                stat_result = call(world, "os:stat", Args::new([candidate.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_10.clone());
                    done_9 = block(async {
                        if !contains(
                            world,
                            &Val::tuple([
                                world.look_up("errno:ENOENT").await?,
                                world.look_up("errno:ESRCH").await?,
                            ]),
                            &world.get(&exc, "errno").await?,
                        )
                        .await?
                        {
                            world
                                .call(
                                    &holders,
                                    "append",
                                    Args::new([Val::tuple([Val::Int(-1), {
                                        let mut shown_11 = String::new();
                                        shown_11.push_str("watched-file stat failed: ");
                                        shown_11 += &shown(world, &candidate, ' ', "").await?;
                                        shown_11.push_str(": ");
                                        shown_11 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_11)
                                    }])]),
                                )
                                .await?;
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            world
                .call(
                    &watched_ids,
                    "add",
                    Args::new([Val::tuple([
                        world.get(&stat_result, "st_dev").await?,
                        world.get(&stat_result, "st_ino").await?,
                    ])]),
                )
                .await?;
            if equal(world, &candidate, &db_path_str).await? {
                db_dev = world.get(&stat_result, "st_dev").await?;
            }
        }
        let mut pid = Val::None;
        if world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?
        {
            let mut done_12 = block(async {
let own_pid = call(world, "os:getpid", Args::default()).await?;
let mut fds = Val::None;
let mut argv = Val::None;
let mut cmdline = Val::None;
let mut fd = Val::None;
let mut fd_path = Val::None;
let mut target = Val::None;
let mut target_is_watched = Val::None;
let mut fd_stat = Val::None;
let mut each_13 = Each::of(world, &call(world, "os:listdir", Args::new([text("/proc")])).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let pid_str = thing_14;
if !(world.is_true(&world.call(&pid_str, "isdigit", Args::default()).await?).await?) {
continue;
}
pid = call(world, "builtins:int", Args::new([pid_str.clone()])).await?;
if equal(world, &pid, &own_pid).await? {
continue;
}
let fd_dir = { let mut shown_15 = String::new();
shown_15.push_str("/proc/");
shown_15 += &shown(world, &pid, ' ', "").await?;
shown_15.push_str("/fd");
Val::from(shown_15) };
let mut done_16 = block(async {
fds = call(world, "os:listdir", Args::new([fd_dir.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_17) = &done_16 {
let error_17 = error_17.clone();
if takes(world, &error_17, &world.name("builtins:OSError")?).await? {
done_16 = block(async {
argv = call(world, "persistence.sqlite._state.holders:_read_proc_argv", Args::new([pid.clone()])).await?;
if !argv.is_none() && world.is_true(&call(world, "persistence.sqlite._state.holders:_looks_like_hermes", Args::new([argv.clone()])).await?).await? && !(world.is_true(&call(world, "persistence.sqlite._state.holders:_argv_scoped_to_other_home", Args::new([argv.clone(), db_path.clone()])).await?).await?) {
cmdline = world.call(&text(" "), "join", Args::new([argv.clone()])).await?;
world.call(&holders, "append", Args::new([Val::tuple([pid.clone(), { let mut shown_18 = String::new();
shown_18.push_str("uninspectable holder: ");
shown_18 += &shown(world, &item(world, &cmdline, &slice(world, Val::None, Val::Int(80), Val::None).await?).await?, ' ', "").await?;
Val::from(shown_18) }])])).await?;
}
return Ok(Flow::Continue);
}).await;
}
}
match done_16? {
Flow::Continue => continue,
Flow::Next | Flow::Return(_) | Flow::Break => {}
}
let mut each_19 = Each::of(world, &fds).await?;
while let Some(thing_20) = each_19.next(world).await? {
fd = thing_20;
fd_path = { let mut shown_21 = String::new();
shown_21 += &shown(world, &fd_dir, ' ', "").await?;
shown_21.push_str("/");
shown_21 += &shown(world, &fd, ' ', "").await?;
Val::from(shown_21) };
let mut done_22 = block(async {
target = call(world, "os:readlink", Args::new([fd_path.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_23) = &done_22 {
let error_23 = error_23.clone();
if takes(world, &error_23, &world.name("builtins:OSError")?).await? {
exc = Val::from(error_23.clone());
done_22 = block(async {
if contains(world, &Val::tuple([world.look_up("errno:ENOENT").await?, world.look_up("errno:ESRCH").await?]), &world.get(&exc, "errno").await?).await? {
return Ok(Flow::Continue);
}
argv = call(world, "persistence.sqlite._state.holders:_read_proc_argv", Args::new([pid.clone()])).await?;
if !argv.is_none() && world.is_true(&call(world, "persistence.sqlite._state.holders:_looks_like_hermes", Args::new([argv.clone()])).await?).await? && !(world.is_true(&call(world, "persistence.sqlite._state.holders:_argv_scoped_to_other_home", Args::new([argv.clone(), db_path.clone()])).await?).await?) {
world.call(&holders, "append", Args::new([Val::tuple([pid.clone(), { let mut shown_24 = String::new();
shown_24.push_str("uninspectable descriptor: ");
shown_24 += &shown(world, &fd_path, ' ', "").await?;
shown_24.push_str(": ");
shown_24 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_24) }])])).await?;
}
return Ok(Flow::Continue);
}).await;
}
}
match done_22? {
Flow::Continue => continue,
Flow::Next | Flow::Return(_) | Flow::Break => {}
}
target_is_watched = Val::Bool(contains(world, &watched, &call(world, "persistence.sqlite._state.holders:canonical_sqlite_path", Args::new([target.clone()])).await?).await?);
let mut done_25 = block(async {
fd_stat = call(world, "os:stat", Args::new([fd_path.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_26) = &done_25 {
let error_26 = error_26.clone();
if takes(world, &error_26, &world.name("builtins:OSError")?).await? {
exc = Val::from(error_26.clone());
done_25 = block(async {
if contains(world, &Val::tuple([world.look_up("errno:ENOENT").await?, world.look_up("errno:ESRCH").await?]), &world.get(&exc, "errno").await?).await? {
return Ok(Flow::Continue);
}
if world.is_true(&target_is_watched).await? {
world.call(&holders, "append", Args::new([Val::tuple([pid.clone(), { let mut shown_27 = String::new();
shown_27.push_str("uninspectable descriptor: ");
shown_27 += &shown(world, &target, ' ', "").await?;
shown_27.push_str(": ");
shown_27 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_27) }])])).await?;
}
else {
argv = call(world, "persistence.sqlite._state.holders:_read_proc_argv", Args::new([pid.clone()])).await?;
if !argv.is_none() && world.is_true(&call(world, "persistence.sqlite._state.holders:_looks_like_hermes", Args::new([argv.clone()])).await?).await? && !(world.is_true(&call(world, "persistence.sqlite._state.holders:_argv_scoped_to_other_home", Args::new([argv.clone(), db_path.clone()])).await?).await?) {
world.call(&holders, "append", Args::new([Val::tuple([pid.clone(), { let mut shown_28 = String::new();
shown_28.push_str("uninspectable descriptor: ");
shown_28 += &shown(world, &target, ' ', "").await?;
shown_28.push_str(": ");
shown_28 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_28) }])])).await?;
}
}
return Ok(Flow::Continue);
}).await;
}
}
match done_25? {
Flow::Continue => continue,
Flow::Next | Flow::Return(_) | Flow::Break => {}
}
if (contains(world, &watched_ids, &Val::tuple([world.get(&fd_stat, "st_dev").await?, world.get(&fd_stat, "st_ino").await?])).await?) || (world.is_true(&target_is_watched).await? && world.is_true(&world.call(&target, "endswith", Args::new([text(" (deleted)")])).await?).await? && !db_dev.is_none() && (equal(world, &world.get(&fd_stat, "st_dev").await?, &db_dev).await?)) {
world.call(&holders, "append", Args::new([Val::tuple([pid.clone(), target.clone()])])).await?;
}
}
}
Ok(Flow::Next)
}).await;
            if let Err(error_29) = &done_12 {
                let error_29 = error_29.clone();
                if takes(world, &error_29, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_29.clone());
                    done_12 = block(async {
world.call(&world.look_up("persistence.sqlite._state.holders:logger").await?, "warning", Args::new([text("Could not prove state.db has no foreign holders; deferring structural maintenance: %s"), exc.clone()])).await?;
world.call(&holders, "append", Args::new([Val::tuple([Val::Int(-1), { let mut shown_30 = String::new();
shown_30.push_str("open-file scan failed: ");
shown_30 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_30) }])])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            done_12?;
            return Ok(holders.clone());
        }
        if world
            .look_up("persistence.sqlite._state.holders:psutil")
            .await?
            .is_none()
        {
            return Ok(list(vec![Val::tuple([
                Val::Int(-1),
                text("open-file scan unavailable"),
            ])]));
        }
        let mut done_31 = block(async {
            let mut opened = Val::None;
            let mut path = Val::None;
            let mut each_32 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.holders:psutil")
                            .await?,
                        "process_iter",
                        Args::new([list(vec![text("pid"), text("open_files")])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_33) = each_32.next(world).await? {
                let process = thing_33;
                let info = world.get(&process, "info").await?;
                pid = call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &info, &text("pid")).await?]),
                )
                .await?;
                if equal(
                    world,
                    &pid,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?
                {
                    continue;
                }
                let mut each_34 = Each::of(world, &{
                    let first_36 = world
                        .call(&info, "get", Args::new([text("open_files")]))
                        .await?;
                    if world.is_true(&first_36).await? {
                        first_36
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_35) = each_34.next(world).await? {
                    opened = thing_35;
                    path = call(
                        world,
                        "builtins:getattr",
                        Args::new([opened.clone(), text("path"), text("")]),
                    )
                    .await?;
                    if world.is_true(&path).await?
                        && (contains(
                            world,
                            &watched,
                            &call(
                                world,
                                "persistence.sqlite._state.holders:canonical_sqlite_path",
                                Args::new([call(
                                    world,
                                    "posixpath:realpath",
                                    Args::new([path.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &holders,
                                "append",
                                Args::new([Val::tuple([pid.clone(), path.clone()])]),
                            )
                            .await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_37) = &done_31 {
            let error_37 = error_37.clone();
            if takes(world, &error_37, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_37.clone());
                done_31 = block(async {
world.call(&world.look_up("persistence.sqlite._state.holders:logger").await?, "warning", Args::new([text("Could not prove state.db has no foreign holders; deferring structural maintenance: %s"), exc.clone()])).await?;
world.call(&holders, "append", Args::new([Val::tuple([Val::Int(-1), { let mut shown_38 = String::new();
shown_38.push_str("open-file scan failed: ");
shown_38 += &shown(world, &exc, ' ', "").await?;
Val::from(shown_38) }])])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        done_31?;
        Ok(holders.clone())
    })
}

/// `persistence.sqlite._state.holders:in_process_state_db_holders`
fn in_process_state_db_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let exclude = locals.take("exclude");
        let other_generations_for_path = world
            .look_up("persistence.sqlite._registry:other_generations_for_path")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &other_generations_for_path,
                        "__call__",
                        Args::new([db_path.clone()]).with("exclude", exclude.clone()),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let description = thing_3;
                all_1.push(Val::tuple([
                    call(world, "os:getpid", Args::default()).await?,
                    description.clone(),
                ]));
            }
            all_1
        }))
    })
}

/// `persistence.sqlite._state.holders:held_store_refusal`
fn held_store_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let command = locals.take("command");
        let force_hint = locals.take("force_hint");
        let holders = call(
            world,
            "persistence.sqlite._state.holders:foreign_state_db_holders",
            Args::new([db_path.clone()]),
        )
        .await?;
        if !world.is_true(&holders).await? {
            return Ok(Val::None);
        }
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        let storage_recovery_docs_url = world
            .look_up("persistence.sqlite._state.errors:STORAGE_RECOVERY_DOCS_URL")
            .await?;
        let by_pid = NewDict::default().done();
        let unknown_ = list(vec![]);
        let mut each_1 = Each::of(world, &holders).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pid = part_3;
            let target = part_4;
            if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || world
                    .is_true(
                        &world
                            .call(&target, "startswith", Args::new([text("uninspectable")]))
                            .await?,
                    )
                    .await?
            {
                world
                    .call(&unknown_, "append", Args::new([target.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &world
                            .call(
                                &by_pid,
                                "setdefault",
                                Args::new([
                                    pid.clone(),
                                    call(world, "builtins:set", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        "add",
                        Args::new([world
                            .get(
                                &call(
                                    world,
                                    "persistence.sqlite._state.holders:Path",
                                    Args::new([world
                                        .call(
                                            &target,
                                            "removesuffix",
                                            Args::new([text(" (deleted)")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                                "name",
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        let mut lines = list(vec![{
            let mut shown_5 = String::new();
            shown_5.push_str("Refusing `hermes sessions ");
            shown_5 += &shown(world, &command, ' ', "").await?;
            shown_5.push_str("`: another process is using ");
            shown_5 += &shown(world, &db_path, ' ', "").await?;
            shown_5.push_str(".");
            Val::from(shown_5)
        }]);
        lines = change(
            world,
            Op::Add,
            &lines,
            &list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &call(world, "builtins:sorted", Args::new([by_pid.clone()])).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let pid_2 = thing_8;
                    all_6.push({
                        let mut shown_9 = String::new();
                        shown_9.push_str("  ");
                        shown_9 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite._state.holders:describe_holder_pid",
                                Args::new([pid_2.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_9.push_str(": ");
                        shown_9 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([item(world, &by_pid, &pid_2).await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_9)
                    });
                }
                all_6
            }),
        )
        .await?;
        if world.is_true(&unknown_).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str(
                            "  cannot prove the database is quiet (holder scan incomplete: ",
                        );
                        shown_10 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &unknown_, &Val::Int(0)).await?,
                                &slice(world, Val::None, Val::Int(120), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_10.push_str(")");
                        Val::from(shown_10)
                    }]),
                )
                .await?;
        }
        let profile_arg = world
            .call(&profile_cli_selector, "__call__", Args::default())
            .await?;
        lines = change(world, Op::Add, &lines, &list(vec![text("Rewriting the database under a live writer is how every agent ends up refusing turns with the retired state.db-wal error. Nothing is lost."), { let mut shown_11 = String::new();
shown_11.push_str("Stop them first (`hermes ");
shown_11 += &shown(world, &profile_arg, ' ', "").await?;
shown_11.push_str("gateway stop`, quit the Desktop app, pause cron), then re-run.");
Val::from(shown_11) }])).await?;
        if world.is_true(&force_hint).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("Override with ");
                        shown_12 += &shown(world, &force_hint, ' ', "").await?;
                        shown_12.push_str(" if you accept the risk.");
                        Val::from(shown_12)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_13 = String::new();
                    shown_13.push_str("Recovery guide: ");
                    shown_13 += &shown(world, &storage_recovery_docs_url, ' ', "").await?;
                    Val::from(shown_13)
                }]),
            )
            .await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `persistence.sqlite._state.holders:live_writer_holds_db`
fn live_writer_holds_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let connect_repair_durable = locals.take("connect_repair_durable");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.holders:foreign_state_db_holders",
                    Args::new([db_path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut probe = Val::None;
        let mut done_1 = block(async {
            probe = world
                .call(
                    &connect_repair_durable,
                    "__call__",
                    Args::new([db_path.clone()]).with("timeout", Val::Float(0.0)),
                )
                .await?;
            world
                .call(
                    &probe,
                    "execute",
                    Args::new([text("PRAGMA locking_mode=EXCLUSIVE")]),
                )
                .await?;
            world
                .call(&probe, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                .await?;
            world
                .call(&probe, "execute", Args::new([text("ROLLBACK")]))
                .await?;
            return Ok(Flow::Return(Val::Bool(false)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite._state.holders:is_sqlite_lock_error",
                            Args::new([exc.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            if !probe.is_none() {
                let mut done_4 = block(async {
                    world
                        .call(
                            &probe,
                            "execute",
                            Args::new([text("PRAGMA locking_mode=NORMAL")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                        done_4 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_4?;
                let mut done_6 = block(async {
                    world.call(&probe, "close", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                        done_6 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_6?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.holders:_read_proc_argv",
        read_proc_argv
    ),
    code!(
        "persistence.sqlite._state.holders:describe_holder_pid",
        describe_holder_pid
    ),
    code!(
        "persistence.sqlite._state.holders:_looks_like_python_executable",
        looks_like_python_executable
    ),
    code!(
        "persistence.sqlite._state.holders:_python_execution_target",
        python_execution_target
    ),
    code!(
        "persistence.sqlite._state.holders:_looks_like_hermes",
        looks_like_hermes
    ),
    code!(
        "persistence.sqlite._state.holders:canonical_sqlite_path",
        canonical_sqlite_path
    ),
    code!("persistence.sqlite._state.holders:_norm_path", norm_path),
    code!(
        "persistence.sqlite._state.holders:_argv_flag_value",
        argv_flag_value
    ),
    code!(
        "persistence.sqlite._state.holders:_argv_env_home",
        argv_env_home
    ),
    code!(
        "persistence.sqlite._state.holders:_store_install_layout",
        store_install_layout
    ),
    code!(
        "persistence.sqlite._state.holders:_names_other_profile",
        names_other_profile
    ),
    code!(
        "persistence.sqlite._state.holders:_argv_home_selection",
        argv_home_selection
    ),
    code!(
        "persistence.sqlite._state.holders:_argv_path_tokens",
        argv_path_tokens
    ),
    code!(
        "persistence.sqlite._state.holders:_argv_scoped_to_other_home",
        argv_scoped_to_other_home
    ),
    code!(
        "persistence.sqlite._state.holders:_sqlite_family",
        sqlite_family
    ),
    code!(
        "persistence.sqlite._state.holders:_windows_restart_manager_holders",
        windows_restart_manager_holders
    ),
    code!(
        "persistence.sqlite._state.holders:foreign_state_db_holders",
        foreign_state_db_holders
    ),
    code!(
        "persistence.sqlite._state.holders:in_process_state_db_holders",
        in_process_state_db_holders
    ),
    code!(
        "persistence.sqlite._state.holders:held_store_refusal",
        held_store_refusal
    ),
    code!(
        "persistence.sqlite._state.holders:live_writer_holds_db",
        live_writer_holds_db
    ),
];
