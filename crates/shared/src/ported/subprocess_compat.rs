//! `hermes_cli._subprocess_compat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli._subprocess_compat:run`
fn run(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stop_historical_updater = world
            .look_up("hermes_cli._old_updater:stop_historical_updater")
            .await?;
        world
            .call(
                &stop_historical_updater,
                "__call__",
                Args::new([text("hermes_cli._subprocess_compat.run")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:harden_git_argv`
fn harden_git_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let out = call(world, "builtins:list", Args::new([args_.clone()])).await?;
        let mut i = Val::Int(0);
        let mut no_signature = Val::None;
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([out.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let tok = item(world, &out, &i).await?;
            if contains(
                world,
                &world
                    .look_up("hermes_cli._subprocess_compat:_GIT_VALUE_OPTS")
                    .await?,
                &tok,
            )
            .await?
            {
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&tok, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?
            {
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                continue;
            }
            if contains(
                world,
                &world
                    .look_up("hermes_cli._subprocess_compat:_DIFF_RENDERING_SUBCOMMANDS")
                    .await?,
                &tok,
            )
            .await?
            {
                no_signature = if contains(
                    world,
                    &world
                        .look_up("hermes_cli._subprocess_compat:_SIGNATURE_SHOWING_SUBCOMMANDS")
                        .await?,
                    &tok,
                )
                .await?
                {
                    list(vec![text("--no-show-signature")])
                } else {
                    list(vec![])
                };
                return op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &out,
                                &slice(
                                    world,
                                    Val::None,
                                    op(world, Op::Add, &i, &Val::Int(1)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            &call(
                                world,
                                "builtins:list",
                                Args::new([world
                                    .look_up("hermes_cli._subprocess_compat:NO_DRIVER_DIFF_FLAGS")
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?,
                        &no_signature,
                    )
                    .await?,
                    &item(
                        world,
                        &out,
                        &slice(
                            world,
                            op(world, Op::Add, &i, &Val::Int(1)).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await;
            }
            return Ok(out.clone());
        }
        Ok(out.clone())
    })
}

/// `hermes_cli._subprocess_compat:split_command_line`
fn split_command_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let shlex = world.look_up("shlex").await?;
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            return world.call(&shlex, "split", Args::new([line.clone()])).await;
        }
        let out = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &shlex,
                    "split",
                    Args::new([line.clone()]).with("posix", Val::Bool(false)),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut tok = thing_2;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([tok.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &tok, &Val::Int(0)).await?,
                    &item(world, &tok, &Val::Int(-1)).await?,
                )
                .await?)
                && (contains(
                    world,
                    &Val::tuple([text("'"), text("\"")]),
                    &item(world, &tok, &Val::Int(0)).await?,
                )
                .await?)
            {
                tok = item(
                    world,
                    &tok,
                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                )
                .await?;
            }
            world.call(&out, "append", Args::new([tok.clone()])).await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli._subprocess_compat:restore_ambient_pythonpath`
fn restore_ambient_pythonpath(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let merged = call(world, "builtins:dict", Args::new([env.clone()])).await?;
        let ambient = call(world, "os:environ.get", Args::new([text("PYTHONPATH")])).await?;
        if world.is_true(&ambient).await? {
            let existing = world
                .call(&merged, "get", Args::new([text("PYTHONPATH"), text("")]))
                .await?;
            put_item(
                world,
                &merged,
                &text("PYTHONPATH"),
                if world.is_true(&existing).await? {
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &ambient,
                            &world.look_up("os:pathsep").await?,
                        )
                        .await?,
                        &existing,
                    )
                    .await?
                } else {
                    ambient.clone()
                },
            )
            .await?;
        }
        Ok(merged.clone())
    })
}

/// `hermes_cli._subprocess_compat:resolve_node_command`
fn resolve_node_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let argv = locals.take("argv");
        let resolved = call(world, "shutil:which", Args::new([name.clone()])).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push({
                let first_2 = resolved.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    name.clone()
                }
            });
            all_1.extend(world.items(&argv).await?);
            all_1
        }))
    })
}

/// `hermes_cli._subprocess_compat:windows_detach_flags`
fn windows_detach_flags(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &world
                    .look_up("hermes_cli._subprocess_compat:_CREATE_NEW_PROCESS_GROUP")
                    .await?,
                &world
                    .look_up("hermes_cli._subprocess_compat:_CREATE_NO_WINDOW")
                    .await?,
            )
            .await?,
            &world
                .look_up("hermes_cli._subprocess_compat:_CREATE_BREAKAWAY_FROM_JOB")
                .await?,
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:windows_detach_flags_without_breakaway`
fn windows_detach_flags_without_breakaway(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        op(
            world,
            Op::Or,
            &world
                .look_up("hermes_cli._subprocess_compat:_CREATE_NEW_PROCESS_GROUP")
                .await?,
            &world
                .look_up("hermes_cli._subprocess_compat:_CREATE_NO_WINDOW")
                .await?,
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:windows_hide_flags`
fn windows_hide_flags(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(
            if world
                .is_true(
                    &world
                        .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                        .await?,
                )
                .await?
            {
                world
                    .look_up("hermes_cli._subprocess_compat:_CREATE_NO_WINDOW")
                    .await?
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `hermes_cli._subprocess_compat:no_prompt_git_kwargs`
fn no_prompt_git_kwargs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = call(
            world,
            "builtins:dict",
            Args::new([world.look_up("os:environ").await?]),
        )
        .await?;
        put_item(world, &env, &text("GIT_TERMINAL_PROMPT"), text("0")).await?;
        put_item(world, &env, &text("GCM_INTERACTIVE"), text("Never")).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("stdin"), world.look_up("subprocess:DEVNULL").await?);
            new_1.put(text("env"), env.clone());
            new_1.put(
                text("creationflags"),
                call(
                    world,
                    "hermes_cli._subprocess_compat:windows_hide_flags",
                    Args::default(),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli._subprocess_compat:suppress_platform_ver_console`
fn suppress_platform_ver_console(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
let platform = world.look_up("platform").await?;
if world.is_true(&call(world, "builtins:hasattr", Args::new([platform.clone(), text("_syscmd_ver")])).await?).await? {
let quiet_syscmd_ver = world.closure("hermes_cli._subprocess_compat:suppress_platform_ver_console.<locals>._quiet_syscmd_ver", &[], suppress_platform_ver_console_quiet_syscmd_ver, vec![Param { name: "system", kind: "", default: Some(text("")) }, Param { name: "release", kind: "", default: Some(text("")) }, Param { name: "version", kind: "", default: Some(text("")) }, Param { name: "supported_platforms", kind: "", default: Some(Val::tuple([text("win32"), text("win16"), text("dos")])) }], &[]);
world.set(&platform, "_syscmd_ver", quiet_syscmd_ver.clone()).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli._subprocess_compat:suppress_platform_ver_console.<locals>._quiet_syscmd_ver`
fn suppress_platform_ver_console_quiet_syscmd_ver(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let system = locals.take("system");
        let release = locals.take("release");
        let version = locals.take("version");
        Ok(Val::tuple([
            system.clone(),
            release.clone(),
            version.clone(),
        ]))
    })
}

/// `hermes_cli._subprocess_compat:windows_detach_popen_kwargs`
fn windows_detach_popen_kwargs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(
                    text("creationflags"),
                    call(
                        world,
                        "hermes_cli._subprocess_compat:windows_detach_flags",
                        Args::default(),
                    )
                    .await?,
                );
                new_1.done()
            });
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("start_new_session"), Val::Bool(true));
            new_2.done()
        })
    })
}

/// `hermes_cli._subprocess_compat:popen_detached`
fn popen_detached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let popen_kwargs = locals.take("popen_kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:Popen",
                    Args::new([argv.clone()])
                        .all_named(&popen_kwargs, world)
                        .await?
                        .all_named(
                            &call(
                                world,
                                "hermes_cli._subprocess_compat:windows_detach_popen_kwargs",
                                Args::default(),
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
if !(world.is_true(&world.look_up("hermes_cli._subprocess_compat:IS_WINDOWS").await?).await?) || (!equal(world, &call(world, "builtins:getattr", Args::new([exc.clone(), text("winerror"), Val::None])).await?, &world.look_up("hermes_cli._subprocess_compat:_ERROR_ACCESS_DENIED").await?).await?) {
return Err(error_2.clone());
}
return Ok(Flow::Return(call(world, "subprocess:Popen", Args::new([argv.clone()]).all_named(&popen_kwargs, world).await?.with("creationflags", call(world, "hermes_cli._subprocess_compat:windows_detach_flags_without_breakaway", Args::default()).await?)).await?));
}).await;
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

/// `hermes_cli._subprocess_compat:reap_in_background`
fn reap_in_background(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let mut done_1 = block(async {
            world
                .call(
                    &call(
                        world,
                        "threading:Thread",
                        Args::default()
                            .with("target", world.get(&proc, "wait").await?)
                            .with("name", {
                                let mut shown_2 = String::new();
                                shown_2.push_str("reap-child-");
                                shown_2 +=
                                    &shown(world, &world.get(&proc, "pid").await?, ' ', "").await?;
                                Val::from(shown_2)
                            })
                            .with("daemon", Val::Bool(true)),
                    )
                    .await?,
                    "start",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli._subprocess_compat:_safe_directory_cache_key`
fn safe_directory_cache_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let home = world
            .call(&env, "get", Args::new([text("HOME"), text("")]))
            .await?;
        let xdg = {
            let first_1 = world
                .call(&env, "get", Args::new([text("XDG_CONFIG_HOME")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "posixpath:join",
                    Args::new([home.clone(), text(".config")]),
                )
                .await?
            }
        };
        let candidates = Val::tuple([
            {
                let first_2 = world
                    .call(&env, "get", Args::new([text("GIT_CONFIG_SYSTEM")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("/etc/gitconfig")
                }
            },
            {
                let first_3 = world
                    .call(&env, "get", Args::new([text("GIT_CONFIG_GLOBAL")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(
                        world,
                        "posixpath:join",
                        Args::new([home.clone(), text(".gitconfig")]),
                    )
                    .await?
                }
            },
            call(
                world,
                "posixpath:join",
                Args::new([xdg.clone(), text("git"), text("config")]),
            )
            .await?,
        ]);
        let file_cache_version = world.look_up("utils:file_cache_version").await?;
        let stamps = list(vec![]);
        let mut each_4 = Each::of(world, &candidates).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let path = thing_5;
            let mut done_6 = block(async {
                world
                    .call(
                        &stamps,
                        "append",
                        Args::new([world
                            .call(&file_cache_version, "__call__", Args::new([path.clone()]))
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                    done_6 = block(async {
                        world
                            .call(&stamps, "append", Args::new([Val::None]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::tuple({
            let mut all_8 = Vec::new();
            all_8.push(
                world
                    .call(&env, "get", Args::new([text("GIT_CONFIG_GLOBAL")]))
                    .await?,
            );
            all_8.push(
                world
                    .call(&env, "get", Args::new([text("GIT_CONFIG_SYSTEM")]))
                    .await?,
            );
            all_8.push(
                world
                    .call(&env, "get", Args::new([text("GIT_CONFIG_NOSYSTEM")]))
                    .await?,
            );
            all_8.push(home.clone());
            all_8.push(
                world
                    .call(&env, "get", Args::new([text("XDG_CONFIG_HOME")]))
                    .await?,
            );
            all_8.push(world.call(&env, "get", Args::new([text("PATH")])).await?);
            all_8.extend(world.items(&stamps).await?);
            all_8
        }))
    })
}

/// `hermes_cli._subprocess_compat:_git_resolver`
fn git_resolver(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let git_resolver = world.look_up("hermes_platform.resolver.git").await?;
            return Ok(Flow::Return(git_resolver.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.name("builtins:ModuleNotFoundError")?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&world.get(&exc, "name").await?).await?
                        && (equal(
                            world,
                            &item(
                                world,
                                &world
                                    .call(
                                        &world.get(&exc, "name").await?,
                                        "split",
                                        Args::new([text("."), Val::Int(1)]),
                                    )
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            &text("hermes_platform"),
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    return Err(error_2.clone());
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

/// `hermes_cli._subprocess_compat:_git_usable`
fn git_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let resolver = call(
            world,
            "hermes_cli._subprocess_compat:_git_resolver",
            Args::default(),
        )
        .await?;
        Ok(if resolver.is_none() {
            Val::Bool(true)
        } else {
            Val::Bool(
                !world
                    .call(&resolver, "resolve_usable_git", Args::new([env.clone()]))
                    .await?
                    .is_none(),
            )
        })
    })
}

/// `hermes_cli._subprocess_compat:_git_argv0_unusable`
fn git_argv0_unusable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        if !world.is_true(&argv).await? {
            return Ok(Val::Bool(false));
        }
        let resolver = call(
            world,
            "hermes_cli._subprocess_compat:_git_resolver",
            Args::default(),
        )
        .await?;
        if resolver.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = world
                .call(
                    &resolver,
                    "is_git_command",
                    Args::new([item(world, &argv, &Val::Int(0)).await?]).with("cwd", cwd.clone()),
                )
                .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &resolver,
                                    "is_usable_git_command",
                                    Args::new([
                                        item(world, &argv, &Val::Int(0)).await?,
                                        env.clone(),
                                    ])
                                    .with("cwd", cwd.clone()),
                                )
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli._subprocess_compat:_user_safe_directories`
fn user_safe_directories(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_env = locals.take("base_env");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_git_usable",
                    Args::new([base_env.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let cache_key = call(
            world,
            "hermes_cli._subprocess_compat:_safe_directory_cache_key",
            Args::new([base_env.clone()]),
        )
        .await?;
        let cached = world
            .call(
                &world
                    .look_up("hermes_cli._subprocess_compat:_safe_directory_cache")
                    .await?,
                "get",
                Args::new([cache_key.clone()]),
            )
            .await?;
        if !cached.is_none() {
            return call(world, "builtins:list", Args::new([cached.clone()])).await;
        }
        let env = call(world, "builtins:dict", Args::new([base_env.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([env.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if (equal(world, &key, &text("GIT_CONFIG_PARAMETERS")).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &key,
                                "startswith",
                                Args::new([world
                                    .look_up(
                                        "hermes_cli._subprocess_compat:_GIT_CONFIG_INJECT_PREFIXES",
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(&env, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        world
            .call(
                &env,
                "pop",
                Args::new([text("GIT_CONFIG_COUNT"), Val::None]),
            )
            .await?;
        put_item(world, &env, &text("GIT_TERMINAL_PROMPT"), text("0")).await?;
        let values = list(vec![]);
        let mut proc = Val::None;
        let mut each_3 = Each::of(world, &Val::tuple([text("--system"), text("--global")])).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let scope = thing_4;
            let mut done_5 = block(async {
                proc = call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("git"),
                        text("config"),
                        scope.clone(),
                        text("-z"),
                        text("--get-all"),
                        text("safe.directory"),
                    ])])
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(5))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("env", env.clone())
                    .with("check", Val::Bool(false))
                    .with(
                        "creationflags",
                        call(
                            world,
                            "hermes_cli._subprocess_compat:windows_hide_flags",
                            Args::default(),
                        )
                        .await?,
                    ),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.look_up("subprocess:SubprocessError").await?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                continue;
            }
            let records = world
                .call(
                    &world.get(&proc, "stdout").await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?;
            if world.is_true(&records).await?
                && (equal(
                    world,
                    &item(world, &records, &Val::Int(-1)).await?,
                    &text(""),
                )
                .await?)
            {
                world.call(&records, "pop", Args::default()).await?;
            }
            world
                .call(&values, "extend", Args::new([records.clone()]))
                .await?;
        }
        let new_7 = call(world, "builtins:list", Args::new([values.clone()])).await?;
        put_item(
            world,
            &world
                .look_up("hermes_cli._subprocess_compat:_safe_directory_cache")
                .await?,
            &cache_key,
            new_7,
        )
        .await?;
        Ok(values.clone())
    })
}

/// `hermes_cli._subprocess_compat:selected_git_env`
fn selected_git_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let env = call(
            world,
            "builtins:dict",
            Args::new([if !base.is_none() {
                base.clone()
            } else {
                world.look_up("os:environ").await?
            }]),
        )
        .await?;
        let mut done_1 = block(async {
            let ensure = world.look_up("pm:ensure").await?;
            return Ok(Flow::Return(
                world
                    .get(
                        &world
                            .call(
                                &ensure,
                                "__call__",
                                Args::new([text("git")]).with("base_env", env.clone()),
                            )
                            .await?,
                        "env",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(env.clone()));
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

/// `hermes_cli._subprocess_compat:expose_pm_git`
fn expose_pm_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        if (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "hermes_cli._subprocess_compat:Path",
                                    Args::new([project_root.clone()]),
                                )
                                .await?,
                                &text(".git"),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let locate_command = world
            .look_up("hermes_platform.resolver:locate_command")
            .await?;
        let store_root = world.look_up("pm.paths:store_root").await?;
        let found = world
            .get(
                &world
                    .call(&locate_command, "__call__", Args::new([text("git")]))
                    .await?,
                "command",
            )
            .await?;
        if world.is_true(&found).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli._subprocess_compat:Path",
                                        Args::new([item(world, &found, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                            "is_relative_to",
                            Args::new([world
                                .call(&store_root, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let ensure = world.look_up("pm:ensure").await?;
        let env = world
            .get(
                &world
                    .call(
                        &ensure,
                        "__call__",
                        Args::new([text("git")]).with("explicit", Val::Bool(true)),
                    )
                    .await?,
                "env",
            )
            .await?;
        let path = {
            let mut found_1 = None;
            let mut each_3 =
                Each::of(world, &world.call(&env, "items", Args::default()).await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let value = part_6;
                if !(equal(
                    world,
                    &world.call(&key, "upper", Args::default()).await?,
                    &text("PATH"),
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(value.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if world.is_true(&path).await? {
            let new_7 = path.clone();
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("PATH"),
                new_7,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:noninteractive_git_env`
fn noninteractive_git_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let env = call(
            world,
            "builtins:dict",
            Args::new([if !base.is_none() {
                base.clone()
            } else {
                world.look_up("os:environ").await?
            }]),
        )
        .await?;
        let safe_directories = call(
            world,
            "hermes_cli._subprocess_compat:_user_safe_directories",
            Args::new([if !base.is_none() {
                base.clone()
            } else {
                world.look_up("os:environ").await?
            }]),
        )
        .await?;
        put_item(world, &env, &text("GIT_TERMINAL_PROMPT"), text("0")).await?;
        put_item(world, &env, &text("GCM_INTERACTIVE"), text("Never")).await?;
        let mut key = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([env.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            key = thing_2;
            if (equal(world, &key, &text("GIT_CONFIG_PARAMETERS")).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &key,
                                "startswith",
                                Args::new([world
                                    .look_up(
                                        "hermes_cli._subprocess_compat:_GIT_CONFIG_INJECT_PREFIXES",
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(&env, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        world
            .call(
                &env,
                "pop",
                Args::new([text("GIT_CONFIG_COUNT"), Val::None]),
            )
            .await?;
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli._subprocess_compat:_GIT_LOCATION_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            key = thing_4;
            world
                .call(&env, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        put_item(
            world,
            &env,
            &text("GIT_CONFIG_GLOBAL"),
            world.look_up("os:devnull").await?,
        )
        .await?;
        put_item(
            world,
            &env,
            &text("GIT_CONFIG_SYSTEM"),
            world.look_up("os:devnull").await?,
        )
        .await?;
        put_item(world, &env, &text("GIT_CONFIG_NOSYSTEM"), text("1")).await?;
        put_item(world, &env, &text("GIT_PAGER"), text("cat")).await?;
        put_item(world, &env, &text("PAGER"), text("cat")).await?;
        put_item(world, &env, &text("GIT_EDITOR"), text("true")).await?;
        let overrides = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli._subprocess_compat:_GIT_CONFIG_OVERRIDES")
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        world
            .call(
                &overrides,
                "extend",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &safe_directories).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let value_2 = thing_7;
                        all_5.push(Val::tuple([text("safe.directory"), value_2.clone()]));
                    }
                    all_5
                })]),
            )
            .await?;
        put_item(
            world,
            &env,
            &text("GIT_CONFIG_COUNT"),
            call(
                world,
                "builtins:str",
                Args::new([call(world, "builtins:len", Args::new([overrides.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        let mut each_8 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([overrides.clone()])).await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            let idx = part_10;
            let [part_12, part_13] = unpack(world, &part_11).await?;
            key = part_12;
            let value = part_13;
            let new_14 = key.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_15 = String::new();
                    shown_15.push_str("GIT_CONFIG_KEY_");
                    shown_15 += &shown(world, &idx, ' ', "").await?;
                    Val::from(shown_15)
                },
                new_14,
            )
            .await?;
            let new_16 = value.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_17 = String::new();
                    shown_17.push_str("GIT_CONFIG_VALUE_");
                    shown_17 += &shown(world, &idx, ' ', "").await?;
                    Val::from(shown_17)
                },
                new_16,
            )
            .await?;
        }
        Ok(env.clone())
    })
}

/// `hermes_cli._subprocess_compat:_honours_no_lazy_fetch`
fn honours_no_lazy_fetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let [part_1, part_2, part_3] = unpack(world, &version).await?;
        let major = part_1;
        let minor = part_2;
        let patch = part_3;
        Ok({
            let first_4 = Val::Bool(
                ordered(
                    world,
                    &version,
                    &world
                        .look_up("hermes_cli._subprocess_compat:_NO_LAZY_FETCH_SINCE")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::Bool((equal(world, &major, &Val::Int(2)).await?) && (ordered(world, &patch, &world.call(&world.look_up("hermes_cli._subprocess_compat:_NO_LAZY_FETCH_BACKPORTS").await?, "get", Args::new([minor.clone(), op(world, Op::Left, &Val::Int(1), &Val::Int(30)).await?])).await?, std::cmp::Ordering::is_ge).await?))
            }
        })
    })
}

/// `hermes_cli._subprocess_compat:_lazy_fetch_honoured`
fn lazy_fetch_honoured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let version = locals.take("version");
        let env = locals.take("env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_honours_no_lazy_fetch",
                    Args::new([version.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let key = Val::tuple([git.clone(), version.clone()]);
        if !contains(
            world,
            &world
                .look_up("hermes_cli._subprocess_compat:_LAZY_FETCH_PROBED")
                .await?,
            &key,
        )
        .await?
        {
            let new_1 = call(
                world,
                "hermes_cli._subprocess_compat:_probe_no_lazy_fetch",
                Args::new([git.clone(), env.clone()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli._subprocess_compat:_LAZY_FETCH_PROBED")
                    .await?,
                &key,
                new_1,
            )
            .await?;
        }
        item(
            world,
            &world
                .look_up("hermes_cli._subprocess_compat:_LAZY_FETCH_PROBED")
                .await?,
            &key,
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:_probe_no_lazy_fetch`
fn probe_no_lazy_fetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.shared("git");
        let env = locals.shared("env");
        env.set({
            let new_1 = NewDict::default();
            new_1.all(&env.get(), world).await?;
            new_1.put(text("GIT_NO_LAZY_FETCH"), text("1"));
            new_1.put(
                text("GIT_CONFIG_GLOBAL"),
                world.look_up("os:devnull").await?,
            );
            new_1.put(
                text("GIT_CONFIG_SYSTEM"),
                world.look_up("os:devnull").await?,
            );
            new_1.put(text("GIT_CONFIG_NOSYSTEM"), text("1"));
            new_1.put(text("GIT_TERMINAL_PROMPT"), text("0"));
            new_1.done()
        });
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "tempfile:TemporaryDirectory",
                Args::default().with("prefix", text("hermes-lazy-fetch-")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let tmp = entered_5;
                let [part_6, part_7] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "hermes_cli._subprocess_compat:Path",
                            Args::new([tmp.clone(), text("src")]),
                        )
                        .await?,
                        call(
                            world,
                            "hermes_cli._subprocess_compat:Path",
                            Args::new([tmp.clone(), text("dst")]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                let src = part_6;
                let dst = part_7;
                let git_ok = world.closure(
                    "hermes_cli._subprocess_compat:_probe_no_lazy_fetch.<locals>.git_ok",
                    &[],
                    probe_no_lazy_fetch_git_ok,
                    vec![Param {
                        name: "args",
                        kind: "*",
                        default: None,
                    }],
                    &[("env", &env), ("git", &git)],
                );
                if world
                    .call(
                        &git_ok,
                        "__call__",
                        Args::new([
                            text("init"),
                            text("-q"),
                            call(world, "builtins:str", Args::new([src.clone()])).await?,
                        ]),
                    )
                    .await?
                    .is_none()
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world
                    .call(
                        &op(world, Op::Div, &src, &text("f")).await?,
                        "write_text",
                        Args::new([text("probe\n")]).with("encoding", text("utf-8")),
                    )
                    .await?;
                let mut blob = Val::None;
                if world
                    .is_true(
                        &world
                            .call(
                                &git_ok,
                                "__call__",
                                Args::new([
                                    text("-C"),
                                    call(world, "builtins:str", Args::new([src.clone()])).await?,
                                    text("add"),
                                    text("f"),
                                ]),
                            )
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &git_ok,
                                    "__call__",
                                    Args::new([
                                        text("-C"),
                                        call(world, "builtins:str", Args::new([src.clone()]))
                                            .await?,
                                        text("-c"),
                                        text("user.name=hermes"),
                                        text("-c"),
                                        text("user.email=hermes@localhost"),
                                        text("-c"),
                                        text("commit.gpgsign=false"),
                                        text("commit"),
                                        text("-q"),
                                        text("-m"),
                                        text("probe"),
                                    ]),
                                )
                                .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &git_ok,
                                    "__call__",
                                    Args::new([
                                        text("-C"),
                                        call(world, "builtins:str", Args::new([src.clone()]))
                                            .await?,
                                        text("config"),
                                        text("uploadpack.allowFilter"),
                                        text("true"),
                                    ]),
                                )
                                .await?,
                        )
                        .await?
                {
                    blob = world
                        .call(
                            &git_ok,
                            "__call__",
                            Args::new([
                                text("-C"),
                                call(world, "builtins:str", Args::new([src.clone()])).await?,
                                text("rev-parse"),
                                text("HEAD:f"),
                            ]),
                        )
                        .await?;
                }
                if blob.is_none()
                    || (world
                        .call(
                            &git_ok,
                            "__call__",
                            Args::new([
                                text("-c"),
                                text("protocol.file.allow=always"),
                                text("clone"),
                                text("-q"),
                                text("--bare"),
                                text("--filter=blob:none"),
                                world.call(&src, "as_uri", Args::default()).await?,
                                call(world, "builtins:str", Args::new([dst.clone()])).await?,
                            ]),
                        )
                        .await?
                        .is_none())
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                let sha = world
                    .call(&world.get(&blob, "stdout").await?, "strip", Args::default())
                    .await?;
                let read = call(
                    world,
                    "hermes_cli._subprocess_compat:bounded_probe_run",
                    Args::new([list(vec![
                        git.get(),
                        text("-C"),
                        call(world, "builtins:str", Args::new([dst.clone()])).await?,
                        text("cat-file"),
                        text("-p"),
                        sha.clone(),
                    ])])
                    .with("timeout", Val::Int(10))
                    .with("env", env.get()),
                )
                .await?;
                let listed = world
                    .call(
                        &git_ok,
                        "__call__",
                        Args::new([
                            text("-C"),
                            call(world, "builtins:str", Args::new([dst.clone()])).await?,
                            text("rev-list"),
                            text("--objects"),
                            text("--missing=print"),
                            text("--all"),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Bool(
                    !read.is_none()
                        && (!equal(world, &world.get(&read, "returncode").await?, &Val::Int(0))
                            .await?)
                        && !listed.is_none()
                        && (contains(
                            world,
                            &world
                                .call(
                                    &world.get(&listed, "stdout").await?,
                                    "split",
                                    Args::default(),
                                )
                                .await?,
                            &{
                                let mut shown_8 = String::new();
                                shown_8.push_str("?");
                                shown_8 += &shown(world, &sha, ' ', "").await?;
                                Val::from(shown_8)
                            },
                        )
                        .await?),
                )));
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
        if let Err(error_9) = &done_2 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli._subprocess_compat:_probe_no_lazy_fetch.<locals>.git_ok`
fn probe_no_lazy_fetch_git_ok(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let env = locals.shared("env");
        let git = locals.shared("git");
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:bounded_probe_run",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push(git.get());
                all_1.extend(world.items(&args_).await?);
                all_1
            })])
            .with("timeout", Val::Int(10))
            .with("env", env.get()),
        )
        .await?;
        Ok(
            if !proc.is_none()
                && (equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?)
            {
                proc.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli._subprocess_compat:supports_no_lazy_fetch`
fn supports_no_lazy_fetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let env = locals.take("env");
        let version = call(
            world,
            "hermes_cli._subprocess_compat:_read_git_version",
            Args::new([git.clone(), env.clone()]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(!version.is_none());
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli._subprocess_compat:_lazy_fetch_honoured",
                    Args::new([git.clone(), version.clone(), env.clone()]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli._subprocess_compat:workspace_git_requirement`
fn workspace_git_requirement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let base = locals.take("base");
        let env = call(
            world,
            "hermes_cli._subprocess_compat:noninteractive_git_env",
            Args::new([call(
                world,
                "hermes_cli._subprocess_compat:_workspace_base",
                Args::new([base.clone()]),
            )
            .await?]),
        )
        .await?;
        let resolved = call(
            world,
            "hermes_cli._subprocess_compat:_workspace_git",
            Args::new([env.clone()]),
        )
        .await?;
        if resolved.is_none()
            || (ordered(
                world,
                &item(world, &resolved, &Val::Int(1)).await?,
                &world
                    .look_up("hermes_cli._subprocess_compat:_MIN_WORKSPACE_GIT")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(text("git 2.31 or newer"));
        }
        let [part_1, part_2] = unpack(world, &resolved).await?;
        let git = part_1;
        let version = part_2;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_lazy_fetch_honoured",
                    Args::new([git.clone(), version.clone(), env.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let probe = call(
            world,
            "hermes_cli._subprocess_compat:_discovery_probe",
            Args::new([
                git.clone(),
                list(vec![
                    text("-C"),
                    call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                    text("config"),
                    text("--get-regexp"),
                    text("^(extensions\\.partialclone|remote\\..*\\.promisor)$"),
                ]),
                env.clone(),
            ]),
        )
        .await?;
        if !probe.is_none()
            && (equal(world, &world.get(&probe, "returncode").await?, &Val::Int(1)).await?)
        {
            return Ok(Val::None);
        }
        Ok(text(
            "git 2.45.1 or newer (or 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4, 2.44.1) for a partial clone",
        ))
    })
}

/// `hermes_cli._subprocess_compat:_discovery_probe`
fn discovery_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let args_ = locals.take("args");
        let env = locals.take("env");
        let timeout = locals.take("timeout");
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:bounded_probe_run",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push(git.clone());
                all_1.extend(world.items(&args_).await?);
                all_1
            })])
            .with("timeout", timeout.clone())
            .with("env", {
                let new_2 = NewDict::default();
                new_2.all(&env, world).await?;
                new_2
                    .all(
                        &world
                            .look_up("hermes_cli._subprocess_compat:_DISCOVERY_LOCALE")
                            .await?,
                        world,
                    )
                    .await?;
                new_2.done()
            })
            .with("text", Val::Bool(false)),
        )
        .await?;
        if proc.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "subprocess:CompletedProcess",
            Args::new([
                world.get(&proc, "args").await?,
                world.get(&proc, "returncode").await?,
                world
                    .call(
                        &world.get(&proc, "stdout").await?,
                        "decode",
                        Args::new([
                            text("utf-8"),
                            world
                                .look_up("hermes_cli._subprocess_compat:_DISCOVERY_DECODE")
                                .await?,
                        ]),
                    )
                    .await?,
                text(""),
            ]),
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:_round_trips`
fn round_trips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(world, "os:fsencode", Args::new([text_.clone()])).await?,
                    &world
                        .call(
                            &text_,
                            "encode",
                            Args::new([
                                text("utf-8"),
                                world
                                    .look_up("hermes_cli._subprocess_compat:_DISCOVERY_DECODE")
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeError")?).await? {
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

/// `hermes_cli._subprocess_compat:_child_expanduser`
fn child_expanduser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let env = locals.take("env");
        if (!equal(world, &value, &text("~")).await?)
            && !(world
                .is_true(
                    &world
                        .call(&value, "startswith", Args::new([text("~/")]))
                        .await?,
                )
                .await?)
        {
            return call(world, "posixpath:expanduser", Args::new([value.clone()])).await;
        }
        let home = world.call(&env, "get", Args::new([text("HOME")])).await?;
        Ok(if world.is_true(&home).await? {
            op(
                world,
                Op::Add,
                &home,
                &item(
                    world,
                    &value,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli._subprocess_compat:_repo_filter_names`
fn repo_filter_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let cwd = locals.take("cwd");
        let env = locals.take("env");
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:_discovery_probe",
            Args::new([
                git.clone(),
                list(vec![
                    text("-C"),
                    call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                    text("config"),
                    text("--includes"),
                    text("--show-origin"),
                    text("-z"),
                    text("--get-regexp"),
                    world
                        .look_up("hermes_cli._subprocess_compat:_DISCOVERY_KEYS_REGEXP")
                        .await?,
                ]),
                env.clone(),
            ]),
        )
        .await?;
        if proc.is_none()
            || (!contains(
                world,
                &Val::tuple([Val::Int(0), Val::Int(1)]),
                &world.get(&proc, "returncode").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let names = list(vec![]);
        let targets = call(world, "builtins:set", Args::default()).await?;
        let mut toplevel = Val::None;
        let fields = world
            .call(
                &world.get(&proc, "stdout").await?,
                "split",
                Args::new([text("\u{0}")]),
            )
            .await?;
        let mut top = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([
                    item(
                        world,
                        &fields,
                        &slice(world, Val::Int(0), Val::None, Val::Int(2)).await?,
                    )
                    .await?,
                    item(
                        world,
                        &fields,
                        &slice(world, Val::Int(1), Val::None, Val::Int(2)).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let origin = part_3;
            let entry = part_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(&entry, "partition", Args::new([text("\n")]))
                    .await?,
            )
            .await?;
            let key = part_5;
            let _unused = part_6;
            let value = part_7;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli._subprocess_compat:_INCLUDE_IF_KEY")
                                .await?,
                            "fullmatch",
                            Args::new([key.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(&names, "append", Args::new([key.clone()]))
                    .await?;
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(&origin, "startswith", Args::new([text("file:")]))
                        .await?,
                )
                .await?)
                || world
                    .is_true(
                        &world
                            .call(&value, "startswith", Args::new([text("%(prefix)/")]))
                            .await?,
                    )
                    .await?
                || !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli._subprocess_compat:_round_trips",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            let mut origin_path = call(
                world,
                "hermes_cli._subprocess_compat:Path",
                Args::new([item(
                    world,
                    &origin,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([text("file:")])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&origin_path, "is_absolute", Args::default())
                        .await?,
                )
                .await?)
            {
                if toplevel.is_none() {
                    top = call(
                        world,
                        "hermes_cli._subprocess_compat:_discovery_probe",
                        Args::new([
                            git.clone(),
                            list(vec![
                                text("-C"),
                                call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                                text("rev-parse"),
                                text("--show-toplevel"),
                            ]),
                            env.clone(),
                        ]),
                    )
                    .await?;
                    if top.is_none()
                        || (!equal(world, &world.get(&top, "returncode").await?, &Val::Int(0))
                            .await?)
                    {
                        return Ok(Val::None);
                    }
                    toplevel = call(
                        world,
                        "hermes_cli._subprocess_compat:Path",
                        Args::new([world
                            .call(
                                &world.get(&top, "stdout").await?,
                                "removesuffix",
                                Args::new([text("\n")]),
                            )
                            .await?]),
                    )
                    .await?;
                }
                origin_path = op(world, Op::Div, &toplevel, &origin_path).await?;
            }
            let expanded = call(
                world,
                "hermes_cli._subprocess_compat:_child_expanduser",
                Args::new([value.clone(), env.clone()]),
            )
            .await?;
            if expanded.is_none() {
                return Ok(Val::None);
            }
            let target = world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &world.get(&origin_path, "parent").await?,
                        &expanded,
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            if (contains(world, &targets, &target).await?)
                || !(world
                    .is_true(&world.call(&target, "exists", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            if !(world
                .is_true(&world.call(&target, "is_file", Args::default()).await?)
                .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([targets.clone()])).await?,
                    &world
                        .look_up("hermes_cli._subprocess_compat:_MAX_INCLUDE_TARGETS")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                return Ok(Val::None);
            }
            world
                .call(&targets, "add", Args::new([target.clone()]))
                .await?;
            let probe = call(
                world,
                "hermes_cli._subprocess_compat:_discovery_probe",
                Args::new([
                    git.clone(),
                    list(vec![
                        text("config"),
                        text("--file"),
                        call(world, "builtins:str", Args::new([target.clone()])).await?,
                        text("--name-only"),
                        text("-z"),
                        text("--get-regexp"),
                        world
                            .look_up("hermes_cli._subprocess_compat:_DISCOVERY_KEYS_REGEXP")
                            .await?,
                    ]),
                    env.clone(),
                ]),
            )
            .await?;
            if probe.is_none()
                || (!contains(
                    world,
                    &Val::tuple([Val::Int(0), Val::Int(1)]),
                    &world.get(&probe, "returncode").await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
            let found = world
                .call(
                    &world.get(&probe, "stdout").await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?;
            if {
                let mut found_8 = false;
                let mut each_10 = Each::of(world, &found).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let name = thing_11;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli._subprocess_compat:_INCLUDE_KEY")
                                        .await?,
                                    "fullmatch",
                                    Args::new([name.clone()]),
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
            } {
                return Ok(Val::None);
            }
            world
                .call(&names, "extend", Args::new([found.clone()]))
                .await?;
        }
        Ok(names.clone())
    })
}

/// `hermes_cli._subprocess_compat:_initialized_submodules`
fn initialized_submodules(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let cwd = locals.take("cwd");
        let env = locals.take("env");
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:_discovery_probe",
            Args::new([
                git.clone(),
                list(vec![
                    text("-C"),
                    call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                    text("ls-files"),
                    text("--stage"),
                    text("-z"),
                    text(":/"),
                ]),
                env.clone(),
            ])
            .with("timeout", Val::Int(5)),
        )
        .await?;
        if proc.is_none() {
            return Ok(Val::None);
        }
        if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
            return Ok(list(vec![]));
        }
        let roots = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&proc, "stdout").await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&entry, "partition", Args::new([text("\t")]))
                    .await?,
            )
            .await?;
            let meta = part_3;
            let _unused = part_4;
            let path = part_5;
            if world
                .is_true(
                    &world
                        .call(&meta, "startswith", Args::new([text("160000 ")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "posixpath:lexists",
                            Args::new([op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &call(
                                        world,
                                        "hermes_cli._subprocess_compat:Path",
                                        Args::new([cwd.clone()]),
                                    )
                                    .await?,
                                    &path,
                                )
                                .await?,
                                &text(".git"),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &roots,
                        "append",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli._subprocess_compat:Path",
                                Args::new([cwd.clone()]),
                            )
                            .await?,
                            &path,
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(roots.clone())
    })
}

/// `hermes_cli._subprocess_compat:_read_git_version`
fn read_git_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let git = locals.take("git");
        let env = locals.take("env");
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:bounded_probe_run",
            Args::new([list(vec![git.clone(), text("--version")])])
                .with("timeout", Val::Int(5))
                .with("env", env.clone()),
        )
        .await?;
        let match_ = if world.is_true(&proc).await?
            && (equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?)
        {
            call(
                world,
                "re:match",
                Args::new([
                    text("git version (\\d+)\\.(\\d+)(?:\\.(\\d+))?"),
                    world.get(&proc, "stdout").await?,
                ]),
            )
            .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&match_).await? {
            Val::tuple([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &match_, &Val::Int(1)).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &match_, &Val::Int(2)).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_1 = item(world, &match_, &Val::Int(3)).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            ])
        } else {
            Val::None
        })
    })
}

/// `hermes_cli._subprocess_compat:_workspace_git`
fn workspace_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let resolver = call(
            world,
            "hermes_cli._subprocess_compat:_git_resolver",
            Args::default(),
        )
        .await?;
        let mut git = if world.is_true(&resolver).await? {
            world
                .get(
                    &world
                        .call(&resolver, "inspect_git", Args::new([env.clone()]))
                        .await?,
                    "executable",
                )
                .await?
        } else {
            Val::None
        };
        if git.is_none() {
            return Ok(Val::None);
        }
        git = call(world, "posixpath:abspath", Args::new([git.clone()])).await?;
        let mut stat = Val::None;
        let mut done_1 = block(async {
            stat = call(world, "os:stat", Args::new([git.clone()])).await?;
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
        let developer_dir = world
            .call(&env, "get", Args::new([text("DEVELOPER_DIR"), text("")]))
            .await?;
        let mut version = Val::None;
        if world.is_true(&resolver).await?
            && !world.is_true(&developer_dir).await?
            && (equal(
                world,
                &call(world, "posixpath:realpath", Args::new([git.clone()])).await?,
                &call(
                    world,
                    "posixpath:realpath",
                    Args::new([world.get(&resolver, "APPLE_GIT_STUB").await?]),
                )
                .await?,
            )
            .await?)
        {
            version = call(
                world,
                "hermes_cli._subprocess_compat:_read_git_version",
                Args::new([git.clone(), env.clone()]),
            )
            .await?;
            return Ok(if world.is_true(&version).await? {
                Val::tuple([git.clone(), version.clone()])
            } else {
                Val::None
            });
        }
        let key = Val::tuple([
            git.clone(),
            world.get(&stat, "st_mtime_ns").await?,
            world.get(&stat, "st_ino").await?,
            developer_dir.clone(),
        ]);
        if !contains(
            world,
            &world
                .look_up("hermes_cli._subprocess_compat:_GIT_VERSIONS")
                .await?,
            &key,
        )
        .await?
        {
            version = call(
                world,
                "hermes_cli._subprocess_compat:_read_git_version",
                Args::new([git.clone(), env.clone()]),
            )
            .await?;
            if version.is_none() {
                return Ok(Val::None);
            }
            let new_3 = version.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli._subprocess_compat:_GIT_VERSIONS")
                    .await?,
                &key,
                new_3,
            )
            .await?;
        }
        Ok(Val::tuple([
            git.clone(),
            item(
                world,
                &world
                    .look_up("hermes_cli._subprocess_compat:_GIT_VERSIONS")
                    .await?,
                &key,
            )
            .await?,
        ]))
    })
}

/// `hermes_cli._subprocess_compat:_workspace_base`
fn workspace_base(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let env = call(
            world,
            "builtins:dict",
            Args::new([if !base.is_none() {
                base.clone()
            } else {
                world.look_up("os:environ").await?
            }]),
        )
        .await?;
        world
            .call(&env, "pop", Args::new([text("GIT_CONFIG"), Val::None]))
            .await?;
        world
            .call(&env, "pop", Args::new([text("GIT_EXEC_PATH"), Val::None]))
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("GIT_LITERAL_PATHSPECS"),
                text("GIT_GLOB_PATHSPECS"),
                text("GIT_NOGLOB_PATHSPECS"),
                text("GIT_ICASE_PATHSPECS"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            world
                .call(&env, "pop", Args::new([name.clone(), Val::None]))
                .await?;
        }
        if (!equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
            && (contains(world, &env, &text("PATH")).await?)
        {
            put_item(
                world,
                &env,
                &text("PATH"),
                call(
                    world,
                    "os:pathsep.join",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &world
                                .call(
                                    &item(world, &env, &text("PATH")).await?,
                                    "split",
                                    Args::new([world.look_up("os:pathsep").await?]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let entry = thing_5;
                            if !(world
                                .is_true(
                                    &call(world, "posixpath:isabs", Args::new([entry.clone()]))
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_3.push(entry.clone());
                        }
                        all_3
                    })]),
                )
                .await?,
            )
            .await?;
        }
        Ok(env.clone())
    })
}

/// `hermes_cli._subprocess_compat:noninteractive_repo_git_env`
fn noninteractive_repo_git_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let base = locals.take("base");
        let guarded = call(
            world,
            "hermes_cli._subprocess_compat:_guarded_workspace",
            Args::new([cwd.clone(), base.clone()]),
        )
        .await?;
        Ok(if world.is_true(&guarded).await? {
            item(world, &guarded, &Val::Int(1)).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli._subprocess_compat:_guarded_workspace`
fn guarded_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let base = locals.take("base");
        let clean = call(
            world,
            "hermes_cli._subprocess_compat:_workspace_base",
            Args::new([base.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_git_usable",
                    Args::new([clean.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let env = call(
            world,
            "hermes_cli._subprocess_compat:noninteractive_git_env",
            Args::new([clean.clone()]),
        )
        .await?;
        let resolved = call(
            world,
            "hermes_cli._subprocess_compat:_workspace_git",
            Args::new([env.clone()]),
        )
        .await?;
        if resolved.is_none()
            || (ordered(
                world,
                &item(world, &resolved, &Val::Int(1)).await?,
                &world
                    .look_up("hermes_cli._subprocess_compat:_MIN_WORKSPACE_GIT")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &resolved).await?;
        let git = part_1;
        let version = part_2;
        world
            .call(
                &env,
                "setdefault",
                Args::new([text("GIT_PROXY_COMMAND"), text("")]),
            )
            .await?;
        world
            .call(
                &env,
                "setdefault",
                Args::new([
                    text("GIT_ALLOW_PROTOCOL"),
                    world
                        .look_up("hermes_cli._subprocess_compat:_INTERNAL_GIT_PROTOCOLS")
                        .await?,
                ]),
            )
            .await?;
        world
            .call(
                &env,
                "update",
                Args::new([world
                    .look_up("hermes_cli._subprocess_compat:NO_LAZY_FETCH_ENV")
                    .await?]),
            )
            .await?;
        let names = list(vec![]);
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                list(vec![
                    call(
                        world,
                        "hermes_cli._subprocess_compat:Path",
                        Args::new([cwd.clone()]),
                    )
                    .await?,
                ]),
                Val::Int(0),
            ]),
        )
        .await?;
        let pending = part_3;
        let mut visited = part_4;
        while world.is_true(&pending).await? {
            let repo = world.call(&pending, "pop", Args::default()).await?;
            visited = change(world, Op::Add, &visited, &Val::Int(1)).await?;
            let found = if ordered(
                world,
                &visited,
                &world
                    .look_up("hermes_cli._subprocess_compat:_MAX_SUBMODULE_REPOS")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli._subprocess_compat:_repo_filter_names",
                    Args::new([git.clone(), repo.clone(), env.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            let subs = if !found.is_none() {
                call(
                    world,
                    "hermes_cli._subprocess_compat:_initialized_submodules",
                    Args::new([git.clone(), repo.clone(), env.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if found.is_none() || subs.is_none() {
                return Ok(Val::None);
            }
            world
                .call(&names, "extend", Args::new([found.clone()]))
                .await?;
            world
                .call(&pending, "extend", Args::new([subs.clone()]))
                .await?;
        }
        let keys = list(vec![]);
        let required = list(vec![]);
        let hooks = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut partial = Val::Bool(false);
        let mut key = Val::None;
        let mut required_key = Val::None;
        let mut each_5 = Each::of(world, &names).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let raw = thing_6;
            key = world.call(&raw, "strip", Args::default()).await?;
            partial = {
                let first_7 = partial.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("hermes_cli._subprocess_compat:_PARTIAL_CLONE_KEY")
                                    .await?,
                                "fullmatch",
                                Args::new([key.clone()]),
                            )
                            .await?]),
                    )
                    .await?
                }
            };
            let hook = world
                .call(
                    &world
                        .look_up("hermes_cli._subprocess_compat:_HOOK_EVENT_KEY")
                        .await?,
                    "fullmatch",
                    Args::new([key.clone()]),
                )
                .await?;
            if !world.is_true(&key).await?
                || (contains(world, &seen, &key).await?)
                || !(world.is_true(&hook).await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli._subprocess_compat:_FILTER_COMMAND_KEY",
                                        )
                                        .await?,
                                    "fullmatch",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                        )
                        .await?)
            {
                continue;
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._subprocess_compat:_round_trips",
                        Args::new([key.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
            world.call(&seen, "add", Args::new([key.clone()])).await?;
            if world.is_true(&hook).await? {
                world
                    .call(
                        &hooks,
                        "append",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("hook.");
                            shown_8 += &shown(
                                world,
                                &world.call(&hook, "group", Args::new([Val::Int(1)])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(".enabled");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
            } else {
                world
                    .call(&keys, "append", Args::new([key.clone()]))
                    .await?;
                required_key = op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &world
                            .call(&key, "rsplit", Args::new([text("."), Val::Int(1)]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    &text(".required"),
                )
                .await?;
                if !contains(world, &seen, &required_key).await? {
                    world
                        .call(&seen, "add", Args::new([required_key.clone()]))
                        .await?;
                    world
                        .call(&required, "append", Args::new([required_key.clone()]))
                        .await?;
                }
            }
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(world, "builtins:len", Args::new([keys.clone()])).await?,
                    &call(world, "builtins:len", Args::new([hooks.clone()])).await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli._subprocess_compat:_MAX_FILTER_KEYS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Val::None);
            }
        }
        if world.is_true(&partial).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._subprocess_compat:_lazy_fetch_honoured",
                        Args::new([git.clone(), version.clone(), env.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let start = call(
            world,
            "builtins:int",
            Args::new([item(world, &env, &text("GIT_CONFIG_COUNT")).await?]),
        )
        .await?;
        let overrides = op(
            world,
            Op::Add,
            &list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &keys).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let key_2 = thing_11;
                    all_9.push(Val::tuple([key_2.clone(), text("")]));
                }
                all_9
            }),
            &list({
                let mut all_12 = Vec::new();
                let mut each_13 =
                    Each::of(world, &op(world, Op::Add, &required, &hooks).await?).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let key_2 = thing_14;
                    all_12.push(Val::tuple([key_2.clone(), text("false")]));
                }
                all_12
            }),
        )
        .await?;
        if world.is_true(&keys).await? {
            put_item(world, &env, &text("GIT_OPTIONAL_LOCKS"), text("0")).await?;
            world
                .call(
                    &overrides,
                    "append",
                    Args::new([Val::tuple([text("diff.autoRefreshIndex"), text("false")])]),
                )
                .await?;
        }
        let mut each_15 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([overrides.clone()])).await?,
        )
        .await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let [part_17, part_18] = unpack(world, &thing_16).await?;
            let offset = part_17;
            let [part_19, part_20] = unpack(world, &part_18).await?;
            key = part_19;
            let value = part_20;
            let new_21 = key.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_22 = String::new();
                    shown_22.push_str("GIT_CONFIG_KEY_");
                    shown_22 +=
                        &shown(world, &op(world, Op::Add, &start, &offset).await?, ' ', "").await?;
                    Val::from(shown_22)
                },
                new_21,
            )
            .await?;
            let new_23 = value.clone();
            put_item(
                world,
                &env,
                &{
                    let mut shown_24 = String::new();
                    shown_24.push_str("GIT_CONFIG_VALUE_");
                    shown_24 +=
                        &shown(world, &op(world, Op::Add, &start, &offset).await?, ' ', "").await?;
                    Val::from(shown_24)
                },
                new_23,
            )
            .await?;
        }
        put_item(
            world,
            &env,
            &text("GIT_CONFIG_COUNT"),
            call(
                world,
                "builtins:str",
                Args::new([op(
                    world,
                    Op::Add,
                    &start,
                    &call(world, "builtins:len", Args::new([overrides.clone()])).await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        Ok(Val::tuple([git.clone(), env.clone()]))
    })
}

/// `hermes_cli._subprocess_compat:workspace_git`
fn workspace_git_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let base = locals.take("base");
        let worktree_add = locals.take("worktree_add");
        let guarded = call(
            world,
            "hermes_cli._subprocess_compat:_guarded_workspace",
            Args::new([cwd.clone(), base.clone()]),
        )
        .await?;
        if guarded.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &guarded).await?;
        let git = part_1;
        let env = part_2;
        if !world.is_true(&worktree_add).await? {
            return call(
                world,
                "hermes_cli._subprocess_compat:WorkspaceGit",
                Args::new([git.clone(), env.clone()]),
            )
            .await;
        }
        let path = call(
            world,
            "hermes_cli._subprocess_compat:_discovery_probe",
            Args::new([
                git.clone(),
                list(vec![
                    text("-C"),
                    call(world, "builtins:str", Args::new([cwd.clone()])).await?,
                    text("rev-parse"),
                    text("--path-format=absolute"),
                    text("--git-path"),
                    text("config.worktree"),
                ]),
                env.clone(),
            ]),
        )
        .await?;
        if path.is_none()
            || (!equal(world, &world.get(&path, "returncode").await?, &Val::Int(0)).await?)
        {
            return Ok(Val::None);
        }
        let copied = call(
            world,
            "hermes_cli._subprocess_compat:Path",
            Args::new([world
                .call(
                    &world.get(&path, "stdout").await?,
                    "removesuffix",
                    Args::new([text("\n")]),
                )
                .await?]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&copied, "exists", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "hermes_cli._subprocess_compat:WorkspaceGit",
                Args::new([git.clone(), env.clone()]),
            )
            .await;
        }
        let proc = call(
            world,
            "hermes_cli._subprocess_compat:_discovery_probe",
            Args::new([
                git.clone(),
                list(vec![
                    text("config"),
                    text("--file"),
                    call(world, "builtins:str", Args::new([copied.clone()])).await?,
                    text("-z"),
                    text("--get-regexp"),
                    text("^include(if\\..*)?\\.path$"),
                ]),
                env.clone(),
            ]),
        )
        .await?;
        if proc.is_none()
            || (!contains(
                world,
                &Val::tuple([Val::Int(0), Val::Int(1)]),
                &world.get(&proc, "returncode").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:filter",
                Args::new([
                    Val::None,
                    world
                        .call(
                            &world.get(&proc, "stdout").await?,
                            "split",
                            Args::new([text("\u{0}")]),
                        )
                        .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let entry = thing_4;
            let value = item(
                world,
                &world
                    .call(&entry, "partition", Args::new([text("\n")]))
                    .await?,
                &Val::Int(2),
            )
            .await?;
            let expanded = call(
                world,
                "hermes_cli._subprocess_compat:_child_expanduser",
                Args::new([value.clone(), env.clone()]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&value, "startswith", Args::new([text("%(prefix)/")]))
                        .await?,
                )
                .await?
                || expanded.is_none()
                || !(world
                    .is_true(&call(world, "posixpath:isabs", Args::new([expanded.clone()])).await?)
                    .await?)
            {
                return Ok(Val::None);
            }
        }
        call(
            world,
            "hermes_cli._subprocess_compat:WorkspaceGit",
            Args::new([git.clone(), env.clone()]),
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:posix_is_zombie`
fn posix_is_zombie(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let fields = world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "hermes_cli._subprocess_compat:Path",
                                            Args::new([{
                                                let mut shown_2 = String::new();
                                                shown_2.push_str("/proc/");
                                                shown_2 += &shown(world, &pid, ' ', "").await?;
                                                shown_2.push_str("/stat");
                                                Val::from(shown_2)
                                            }]),
                                        )
                                        .await?,
                                        "read_bytes",
                                        Args::default(),
                                    )
                                    .await?,
                                "rsplit",
                                Args::new([Val::from(vec![41]), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "split",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &item(world, &fields, &Val::Int(0)).await?,
                    &Val::from(vec![90]),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    let mut done_4 = block(async {
                        let r = call(
                            world,
                            "subprocess:run",
                            Args::new([list(vec![
                                text("ps"),
                                text("-o"),
                                text("state="),
                                text("-p"),
                                call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            ])])
                            .with("capture_output", Val::Bool(true))
                            .with("text", Val::Bool(true))
                            .with("encoding", text("utf-8"))
                            .with("errors", text("replace"))
                            .with("timeout", Val::Int(5))
                            .with("check", Val::Bool(false)),
                        )
                        .await?;
                        return Ok(Flow::Return({
                            let first_5 = Val::Bool(
                                equal(world, &world.get(&r, "returncode").await?, &Val::Int(0))
                                    .await?,
                            );
                            if world.is_true(&first_5).await? {
                                world
                                    .call(
                                        &world
                                            .call(
                                                &world.get(&r, "stdout").await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?,
                                        "startswith",
                                        Args::new([text("Z")]),
                                    )
                                    .await?
                            } else {
                                first_5
                            }
                        }));
                    })
                    .await;
                    if let Err(error_6) = &done_4 {
                        let error_6 = error_6.clone();
                        if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                            done_4 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:IndexError")?,
                    world.name("builtins:PermissionError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli._subprocess_compat:win32_pid_exists`
fn win32_pid_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let ctypes = world.look_up("ctypes").await?;
            let kernel32 = world.get(&ctypes, "windll.kernel32").await?;
            let new_2 = world.get(&ctypes, "c_void_p").await?;
            world
                .set(
                    &world.get(&kernel32, "OpenProcess").await?,
                    "restype",
                    new_2,
                )
                .await?;
            let new_3 = world.get(&ctypes, "c_uint").await?;
            world
                .set(
                    &world.get(&kernel32, "WaitForSingleObject").await?,
                    "restype",
                    new_3,
                )
                .await?;
            let new_4 = world.get(&ctypes, "c_uint").await?;
            world
                .set(
                    &world.get(&kernel32, "GetLastError").await?,
                    "restype",
                    new_4,
                )
                .await?;
            let [part_5, part_6] =
                unpack(world, &Val::tuple([Val::Int(4096), Val::Int(1_048_576)])).await?;
            let process_query_limited_information = part_5;
            let synchronize = part_6;
            let [part_7, part_8] = unpack(world, &Val::tuple([Val::Int(258), Val::Int(5)])).await?;
            let wait_timeout = part_7;
            let error_access_denied = part_8;
            let handle = world
                .call(
                    &kernel32,
                    "OpenProcess",
                    Args::new([
                        op(
                            world,
                            Op::Or,
                            &process_query_limited_information,
                            &synchronize,
                        )
                        .await?,
                        Val::Bool(false),
                        pid.clone(),
                    ]),
                )
                .await?;
            if !world.is_true(&handle).await? {
                return Ok(Flow::Return(Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&kernel32, "GetLastError", Args::default())
                            .await?,
                        &error_access_denied,
                    )
                    .await?,
                )));
            }
            let done_9 = block(async {
                return Ok(Flow::Return(Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &kernel32,
                                "WaitForSingleObject",
                                Args::new([handle.clone(), Val::Int(0)]),
                            )
                            .await?,
                        &wait_timeout,
                    )
                    .await?,
                )));
            })
            .await;
            let end_10 = block(async {
                world
                    .call(&kernel32, "CloseHandle", Args::new([handle.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_10 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_9? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:AttributeError")?,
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

/// `hermes_cli._subprocess_compat:pid_exists_stdlib`
fn pid_exists_stdlib(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pid = locals.take("pid");
        pid = call(world, "builtins:int", Args::new([pid.clone()])).await?;
        if world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli._subprocess_compat:win32_pid_exists",
                Args::new([pid.clone()]),
            )
            .await;
        }
        let mut done_1 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli._subprocess_compat:posix_is_zombie",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                            )
                            .await?),
                    )));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:OverflowError")?,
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
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._subprocess_compat:posix_is_zombie",
                        Args::new([pid.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli._subprocess_compat:process_start_time_stdlib`
fn process_start_time_stdlib(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "hermes_cli._subprocess_compat:Path",
                                                        Args::new([{
                                                            let mut shown_2 = String::new();
                                                            shown_2.push_str("/proc/");
                                                            shown_2 += &shown(
                                                                world,
                                                                &call(
                                                                    world,
                                                                    "builtins:int",
                                                                    Args::new([pid.clone()]),
                                                                )
                                                                .await?,
                                                                ' ',
                                                                "",
                                                            )
                                                            .await?;
                                                            shown_2.push_str("/stat");
                                                            Val::from(shown_2)
                                                        }]),
                                                    )
                                                    .await?,
                                                    "read_bytes",
                                                    Args::default(),
                                                )
                                                .await?,
                                            "rsplit",
                                            Args::new([Val::from(vec![41]), Val::Int(1)]),
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(19),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:IndexError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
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

/// `hermes_cli._subprocess_compat:_process_start_time`
fn process_start_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &get_process_start_time,
                        "__call__",
                        Args::new([pid.clone()]),
                    )
                    .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:_text_names_hermes`
fn text_names_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "re:split",
                    Args::new([
                        text("[\\\\/\\s=,;\\\"']+"),
                        world.call(&text_, "lower", Args::default()).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let token = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(
                                &token,
                                "startswith",
                                Args::new([Val::tuple([text("hermes"), text(".hermes")])]),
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
        }))
    })
}

/// `hermes_cli._subprocess_compat:_process_command_is_hermes`
fn process_command_is_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let process = world
                .call(&psutil, "Process", Args::new([pid.clone()]))
                .await?;
            let command = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([{
                        let first_2 = world.call(&process, "cmdline", Args::default()).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?;
            let executable = {
                let first_3 = world.call(&process, "exe", Args::default()).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            };
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli._subprocess_compat:_text_names_hermes",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &command, ' ', "").await?;
                        shown_4.push_str(" ");
                        shown_4 += &shown(world, &executable, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli._subprocess_compat:pid_is_hermes`
fn pid_is_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let expected_start_time = locals.take("expected_start_time");
        if !(world
            .is_instance(&pid, &world.name("builtins:int")?)
            .await?)
            || world
                .is_instance(&pid, &world.name("builtins:bool")?)
                .await?
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            if expected_start_time.is_none() {
                return Ok(Val::Bool(true));
            }
            let mut done_1 = block(async {
                return Ok(Flow::Return(Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "hermes_cli._subprocess_compat:_process_start_time",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                        &expected_start_time,
                    )
                    .await?,
                )));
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
        }
        let mut current_start_time = Val::None;
        let mut done_3 = block(async {
            current_start_time = call(
                world,
                "hermes_cli._subprocess_compat:_process_start_time",
                Args::new([pid.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if current_start_time.is_none() {
            return Ok(Val::Bool(false));
        }
        if !expected_start_time.is_none()
            && (!equal(world, &current_start_time, &expected_start_time).await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli._subprocess_compat:_process_command_is_hermes",
                    Args::new([pid.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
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
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:kill_process_tree`
fn kill_process_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let grace = locals.take("grace");
        let mut done_1 = block(async {
            let deadline_kill_tree = world.look_up("agent.deadline:kill_process_tree").await?;
            if (ordered(world, &grace, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && !(world
                    .is_true(
                        &world
                            .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                            .await?,
                    )
                    .await?)
            {
                let signal = world.look_up("signal").await?;
                let mut leads_group = Val::None;
                let mut done_2 = block(async {
                    leads_group = Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "os:getpgid",
                                Args::new([world.get(&proc, "pid").await?]),
                            )
                            .await?,
                            &world.get(&proc, "pid").await?,
                        )
                        .await?,
                    );
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:ProcessLookupError")?).await? {
                        done_2 = block(async {
                            leads_group = Val::Bool(false);
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                world
                    .call(
                        &deadline_kill_tree,
                        "__call__",
                        Args::new([world.get(&proc, "pid").await?])
                            .with("sig", world.get(&signal, "SIGTERM").await?),
                    )
                    .await?;
                let mut done_4 = block(async {
                    world
                        .call(
                            &proc,
                            "wait",
                            Args::default().with("timeout", grace.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(
                        world,
                        &error_5,
                        &world.look_up("subprocess:TimeoutExpired").await?,
                    )
                    .await?
                    {
                        done_4 = block(async { Ok(Flow::Next) }).await;
                    }
                } else if matches!(done_4, Ok(Flow::Next)) {
                    done_4 = block(async {
                        if world.is_true(&leads_group).await? {
                            let mut done_6 = block(async {
                                call(
                                    world,
                                    "os:killpg",
                                    Args::new([
                                        world.get(&proc, "pid").await?,
                                        world.get(&signal, "SIGKILL").await?,
                                    ]),
                                )
                                .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_7) = &done_6 {
                                let error_7 = error_7.clone();
                                if takes(
                                    world,
                                    &error_7,
                                    &world.name("builtins:ProcessLookupError")?,
                                )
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
                        }
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            world
                .call(
                    &deadline_kill_tree,
                    "__call__",
                    Args::new([world.get(&proc, "pid").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli._subprocess_compat:_legacy_kill_process_tree",
                        Args::new([proc.clone()]),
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
        let mut done_9 = block(async {
            world.call(&proc, "kill", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                done_9 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:_legacy_kill_process_tree`
fn legacy_kill_process_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?)
        {
            let mut done_1 = block(async {
                let signal = world.look_up("signal").await?;
                let pgid = call(
                    world,
                    "os:getpgid",
                    Args::new([world.get(&proc, "pid").await?]),
                )
                .await?;
                if equal(world, &pgid, &world.get(&proc, "pid").await?).await? {
                    call(
                        world,
                        "os:killpg",
                        Args::new([pgid.clone(), world.get(&signal, "SIGKILL").await?]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_3 = block(async {
            world.call(&proc, "kill", Args::default()).await?;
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
        if world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            let mut done_5 = block(async {
                call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("taskkill"),
                        text("/T"),
                        text("/F"),
                        text("/PID"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&proc, "pid").await?]),
                        )
                        .await?,
                    ])])
                    .with("stdout", world.look_up("subprocess:DEVNULL").await?)
                    .with("stderr", world.look_up("subprocess:DEVNULL").await?)
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("timeout", Val::Int(2))
                    .with("check", Val::Bool(false))
                    .with(
                        "creationflags",
                        call(
                            world,
                            "hermes_cli._subprocess_compat:windows_hide_flags",
                            Args::default(),
                        )
                        .await?,
                    ),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._subprocess_compat:bounded_probe_run`
fn bounded_probe_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let timeout = locals.take("timeout");
        let errors = locals.take("errors");
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        let raise_on_spawn_failure = locals.take("raise_on_spawn_failure");
        let input = locals.take("input");
        let mut owned = locals.take("owned");
        let text_ = locals.take("text");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_git_argv0_unusable",
                    Args::new([argv.clone(), env.clone()]).with("cwd", cwd.clone()),
                )
                .await?,
            )
            .await?
        {
            if world.is_true(&raise_on_spawn_failure).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:FileNotFoundError",
                        Args::new([
                            world.look_up("errno:ENOENT").await?,
                            text("git is unavailable"),
                            call(
                                world,
                                "os:fspath",
                                Args::new([item(world, &argv, &Val::Int(0)).await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        let popen_kwargs = if world
            .is_true(
                &world
                    .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            {
                let new_1 = NewDict::default();
                new_1.put(
                    text("creationflags"),
                    call(
                        world,
                        "hermes_cli._subprocess_compat:windows_hide_flags",
                        Args::default(),
                    )
                    .await?,
                );
                new_1.done()
            }
        } else {
            {
                let new_2 = NewDict::default();
                new_2.put(text("process_group"), Val::Int(0));
                new_2.done()
            }
        };
        let mut job = Val::None;
        let mut proc = Val::None;
        let mut done_3 = block(async {
            let spawn_server = world
                .look_up("hermes_cli.local_runtime.processes:spawn_server")
                .await?;
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &spawn_server,
                        "__call__",
                        Args::new([call(world, "builtins:list", Args::new([argv.clone()])).await?])
                            .with("stdout", world.look_up("subprocess:PIPE").await?)
                            .with("stderr", world.look_up("subprocess:PIPE").await?)
                            .with(
                                "stdin",
                                if input.is_none() {
                                    world.look_up("subprocess:DEVNULL").await?
                                } else {
                                    world.look_up("subprocess:PIPE").await?
                                },
                            )
                            .with("text", text_.clone())
                            .with(
                                "encoding",
                                if world.is_true(&text_).await? {
                                    text("utf-8")
                                } else {
                                    Val::None
                                },
                            )
                            .with(
                                "errors",
                                if world.is_true(&text_).await? {
                                    errors.clone()
                                } else {
                                    Val::None
                                },
                            )
                            .with(
                                "env",
                                if !env.is_none() {
                                    call(world, "builtins:dict", Args::new([env.clone()])).await?
                                } else {
                                    Val::None
                                },
                            )
                            .with("cwd", cwd.clone())
                            .all_named(&popen_kwargs, world)
                            .await?,
                    )
                    .await?,
            )
            .await?;
            proc = part_4;
            job = part_5;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    if world.is_true(&raise_on_spawn_failure).await? {
                        return Err(error_6.clone());
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        owned = {
            let first_7 = owned.clone();
            if world.is_true(&first_7).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .look_up("hermes_cli._subprocess_compat:IS_WINDOWS")
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_7
            }
        };
        let mut release_process_group_once_empty = Val::None;
        if world.is_true(&owned).await? {
            let own_process_groups = world
                .look_up("hermes_cli.process_identity:own_process_groups")
                .await?;
            release_process_group_once_empty = world
                .look_up("hermes_cli.process_identity:release_process_group_once_empty")
                .await?;
            world
                .call(
                    &own_process_groups,
                    "__call__",
                    Args::new([list(vec![world.get(&proc, "pid").await?])]),
                )
                .await?;
        }
        let mut stdout = Val::None;
        let mut stderr = Val::None;
        let mut done_8 = block(async {
            let [part_9, part_10] = unpack(
                world,
                &world
                    .call(
                        &proc,
                        "communicate",
                        Args::default()
                            .with("input", input.clone())
                            .with("timeout", timeout.clone()),
                    )
                    .await?,
            )
            .await?;
            stdout = part_9;
            stderr = part_10;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_8 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_8 = block(async {
                    call(
                        world,
                        "hermes_cli._subprocess_compat:_close_job",
                        Args::new([job.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "hermes_cli._subprocess_compat:kill_and_drain",
                        Args::new([proc.clone(), Val::Int(1)]),
                    )
                    .await?;
                    if world.is_true(&owned).await? {
                        world
                            .call(
                                &release_process_group_once_empty,
                                "__call__",
                                Args::new([world.get(&proc, "pid").await?])
                                    .with("proc", proc.clone()),
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli._subprocess_compat:_close_job",
            Args::new([job.clone()]),
        )
        .await?;
        if world.is_true(&owned).await? {
            world
                .call(
                    &release_process_group_once_empty,
                    "__call__",
                    Args::new([world.get(&proc, "pid").await?])
                        .with("proc", proc.clone())
                        .with("timeout", Val::Int(0)),
                )
                .await?;
        }
        call(
            world,
            "subprocess:CompletedProcess",
            Args::new([
                call(world, "builtins:list", Args::new([argv.clone()])).await?,
                world.get(&proc, "returncode").await?,
                stdout.clone(),
                stderr.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli._subprocess_compat:kill_and_drain`
fn kill_and_drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let seconds = locals.take("seconds");
        call(
            world,
            "hermes_cli._subprocess_compat:kill_process_tree",
            Args::new([proc.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &proc,
                        "communicate",
                        Args::default().with("timeout", seconds.clone()),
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
                    world.name("builtins:ValueError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    let value_3 = Val::None;
                    world.set(&proc, "stdin", value_3.clone()).await?;
                    world.set(&proc, "stdout", value_3.clone()).await?;
                    world.set(&proc, "stderr", value_3.clone()).await?;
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

/// `hermes_cli._subprocess_compat:_close_job`
fn close_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        if job.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world.call(&job, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli._subprocess_compat:bounded_git_probe`
fn bounded_git_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let timeout = locals.take("timeout");
        let env = locals.take("env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._subprocess_compat:_git_argv0_unusable",
                    Args::new([argv.clone(), env.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text(""));
        }
        let result = call(
            world,
            "hermes_cli._subprocess_compat:bounded_probe_run",
            Args::new([argv.clone()])
                .with("timeout", timeout.clone())
                .with("env", {
                    let new_1 = NewDict::default();
                    new_1
                        .all(
                            &{
                                let first_2 = env.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    call(
                                        world,
                                        "hermes_cli._subprocess_compat:noninteractive_git_env",
                                        Args::default(),
                                    )
                                    .await?
                                }
                            },
                            world,
                        )
                        .await?;
                    new_1
                        .all(
                            &world
                                .look_up("hermes_cli._subprocess_compat:NO_LAZY_FETCH_ENV")
                                .await?,
                            world,
                        )
                        .await?;
                    new_1.done()
                }),
        )
        .await?;
        if result.is_none()
            || (!equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?)
        {
            return Ok(text(""));
        }
        world
            .call(
                &{
                    let first_3 = world.get(&result, "stdout").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli._subprocess_compat:run", run),
    code!(
        "hermes_cli._subprocess_compat:harden_git_argv",
        harden_git_argv
    ),
    code!(
        "hermes_cli._subprocess_compat:split_command_line",
        split_command_line
    ),
    code!(
        "hermes_cli._subprocess_compat:restore_ambient_pythonpath",
        restore_ambient_pythonpath
    ),
    code!(
        "hermes_cli._subprocess_compat:resolve_node_command",
        resolve_node_command
    ),
    code!(
        "hermes_cli._subprocess_compat:windows_detach_flags",
        windows_detach_flags
    ),
    code!(
        "hermes_cli._subprocess_compat:windows_detach_flags_without_breakaway",
        windows_detach_flags_without_breakaway
    ),
    code!(
        "hermes_cli._subprocess_compat:windows_hide_flags",
        windows_hide_flags
    ),
    code!(
        "hermes_cli._subprocess_compat:no_prompt_git_kwargs",
        no_prompt_git_kwargs
    ),
    code!(
        "hermes_cli._subprocess_compat:suppress_platform_ver_console",
        suppress_platform_ver_console
    ),
    code!(
        "hermes_cli._subprocess_compat:windows_detach_popen_kwargs",
        windows_detach_popen_kwargs
    ),
    code!(
        "hermes_cli._subprocess_compat:popen_detached",
        popen_detached
    ),
    code!(
        "hermes_cli._subprocess_compat:reap_in_background",
        reap_in_background
    ),
    code!(
        "hermes_cli._subprocess_compat:_safe_directory_cache_key",
        safe_directory_cache_key
    ),
    code!("hermes_cli._subprocess_compat:_git_resolver", git_resolver),
    code!("hermes_cli._subprocess_compat:_git_usable", git_usable),
    code!(
        "hermes_cli._subprocess_compat:_git_argv0_unusable",
        git_argv0_unusable
    ),
    code!(
        "hermes_cli._subprocess_compat:_user_safe_directories",
        user_safe_directories
    ),
    code!(
        "hermes_cli._subprocess_compat:selected_git_env",
        selected_git_env
    ),
    code!("hermes_cli._subprocess_compat:expose_pm_git", expose_pm_git),
    code!(
        "hermes_cli._subprocess_compat:noninteractive_git_env",
        noninteractive_git_env
    ),
    code!(
        "hermes_cli._subprocess_compat:_honours_no_lazy_fetch",
        honours_no_lazy_fetch
    ),
    code!(
        "hermes_cli._subprocess_compat:_lazy_fetch_honoured",
        lazy_fetch_honoured
    ),
    code!(
        "hermes_cli._subprocess_compat:_probe_no_lazy_fetch",
        probe_no_lazy_fetch
    ),
    code!(
        "hermes_cli._subprocess_compat:supports_no_lazy_fetch",
        supports_no_lazy_fetch
    ),
    code!(
        "hermes_cli._subprocess_compat:workspace_git_requirement",
        workspace_git_requirement
    ),
    code!(
        "hermes_cli._subprocess_compat:_discovery_probe",
        discovery_probe
    ),
    code!("hermes_cli._subprocess_compat:_round_trips", round_trips),
    code!(
        "hermes_cli._subprocess_compat:_child_expanduser",
        child_expanduser
    ),
    code!(
        "hermes_cli._subprocess_compat:_repo_filter_names",
        repo_filter_names
    ),
    code!(
        "hermes_cli._subprocess_compat:_initialized_submodules",
        initialized_submodules
    ),
    code!(
        "hermes_cli._subprocess_compat:_read_git_version",
        read_git_version
    ),
    code!(
        "hermes_cli._subprocess_compat:_workspace_git",
        workspace_git
    ),
    code!(
        "hermes_cli._subprocess_compat:_workspace_base",
        workspace_base
    ),
    code!(
        "hermes_cli._subprocess_compat:noninteractive_repo_git_env",
        noninteractive_repo_git_env
    ),
    code!(
        "hermes_cli._subprocess_compat:_guarded_workspace",
        guarded_workspace
    ),
    code!(
        "hermes_cli._subprocess_compat:workspace_git",
        workspace_git_2
    ),
    code!(
        "hermes_cli._subprocess_compat:posix_is_zombie",
        posix_is_zombie
    ),
    code!(
        "hermes_cli._subprocess_compat:win32_pid_exists",
        win32_pid_exists
    ),
    code!(
        "hermes_cli._subprocess_compat:pid_exists_stdlib",
        pid_exists_stdlib
    ),
    code!(
        "hermes_cli._subprocess_compat:process_start_time_stdlib",
        process_start_time_stdlib
    ),
    code!(
        "hermes_cli._subprocess_compat:_process_start_time",
        process_start_time
    ),
    code!(
        "hermes_cli._subprocess_compat:_text_names_hermes",
        text_names_hermes
    ),
    code!(
        "hermes_cli._subprocess_compat:_process_command_is_hermes",
        process_command_is_hermes
    ),
    code!("hermes_cli._subprocess_compat:pid_is_hermes", pid_is_hermes),
    code!(
        "hermes_cli._subprocess_compat:kill_process_tree",
        kill_process_tree
    ),
    code!(
        "hermes_cli._subprocess_compat:_legacy_kill_process_tree",
        legacy_kill_process_tree
    ),
    code!(
        "hermes_cli._subprocess_compat:bounded_probe_run",
        bounded_probe_run
    ),
    code!(
        "hermes_cli._subprocess_compat:kill_and_drain",
        kill_and_drain
    ),
    code!("hermes_cli._subprocess_compat:_close_job", close_job),
    code!(
        "hermes_cli._subprocess_compat:bounded_git_probe",
        bounded_git_probe
    ),
];
