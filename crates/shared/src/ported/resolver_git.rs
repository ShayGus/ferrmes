//! `hermes_platform.resolver.git` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.resolver.git:GitResolution.usable`
fn git_resolution_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            (equal(world, &world.get(&this, "status").await?, &text("usable")).await?)
                && (!world.get(&this, "executable").await?.is_none()),
        ))
    })
}

/// `hermes_platform.resolver.git:_CltGitCache.__init__`
fn clt_git_cache_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let negative_ttl_s = locals.take("negative_ttl_s");
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_probe_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_negative_ttl_s", negative_ttl_s.clone())
            .await?;
        world.set(&this, "_usable", Val::None).await?;
        world.set(&this, "_expires_at", Val::None).await?;
        Ok(Val::None)
    })
}

/// `hermes_platform.resolver.git:_CltGitCache.clear`
fn clt_git_cache_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_usable", Val::None).await?;
            world.set(&this, "_expires_at", Val::None).await?;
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

/// `hermes_platform.resolver.git:_CltGitCache.check`
fn clt_git_cache_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let probe = locals.take("probe");
        let cached = locals.take("cached");
        let now_fn = locals.take("now_fn");
        let mut hit = Val::None;
        if world.is_true(&cached).await? {
            hit = world
                .call(
                    &this,
                    "_read_cached",
                    Args::new([world.call(&now_fn, "__call__", Args::default()).await?]),
                )
                .await?;
            if !hit.is_none() {
                return Ok(hit.clone());
            }
        }
        let scope_1 = world.get(&this, "_probe_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&cached).await? {
                hit = world
                    .call(
                        &this,
                        "_read_cached",
                        Args::new([world.call(&now_fn, "__call__", Args::default()).await?]),
                    )
                    .await?;
                if !hit.is_none() {
                    return Ok(Flow::Return(hit.clone()));
                }
            }
            let usable = call(
                world,
                "builtins:bool",
                Args::new([world.call(&probe, "__call__", Args::default()).await?]),
            )
            .await?;
            let scope_3 = world.get(&this, "_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world.set(&this, "_usable", usable.clone()).await?;
                world
                    .set(
                        &this,
                        "_expires_at",
                        if world.is_true(&usable).await? {
                            Val::None
                        } else {
                            op(
                                world,
                                Op::Add,
                                &world.call(&now_fn, "__call__", Args::default()).await?,
                                &world.get(&this, "_negative_ttl_s").await?,
                            )
                            .await?
                        },
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(usable.clone()));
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

/// `hermes_platform.resolver.git:_CltGitCache._read_cached`
fn clt_git_cache_read_cached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.take("now");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.get(&this, "_usable").await?.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            if (world.get(&this, "_expires_at").await?.is_none())
                || (ordered(
                    world,
                    &now,
                    &world.get(&this, "_expires_at").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return Ok(Flow::Return(world.get(&this, "_usable").await?));
            }
            world.set(&this, "_usable", Val::None).await?;
            world.set(&this, "_expires_at", Val::None).await?;
            return Ok(Flow::Return(Val::None));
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

/// `hermes_platform.resolver.git:clear_git_usability_cache`
fn clear_git_usability_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_platform.resolver.git:_CLT_CACHE")
                    .await?,
                "clear",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_platform.resolver.git:_env_lookup`
fn env_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let name = locals.take("name");
        let case_insensitive = locals.take("case_insensitive");
        if contains(world, &env, &name).await? {
            return Ok(Val::tuple([
                Val::Bool(true),
                item(world, &env, &name).await?,
            ]));
        }
        if world.is_true(&case_insensitive).await? {
            let upper = world.call(&name, "upper", Args::default()).await?;
            let mut each_1 =
                Each::of(world, &world.call(&env, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                if equal(
                    world,
                    &world.call(&key, "upper", Args::default()).await?,
                    &upper,
                )
                .await?
                {
                    return Ok(Val::tuple([Val::Bool(true), value.clone()]));
                }
            }
        }
        Ok(Val::tuple([Val::Bool(false), Val::None]))
    })
}

/// `hermes_platform.resolver.git:_lookup_context_for_env`
fn lookup_context_for_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if env.is_none() {
            return call(
                world,
                "hermes_platform.resolver.git:LookupContext",
                Args::default(),
            )
            .await;
        }
        let case_insensitive =
            Val::Bool(equal(world, &world.look_up("os:name").await?, &text("nt")).await?);
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_platform.resolver.git:_env_lookup",
                Args::new([env.clone(), text("PATH")])
                    .with("case_insensitive", case_insensitive.clone()),
            )
            .await?,
        )
        .await?;
        let has_path = part_1;
        let path_val = part_2;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_platform.resolver.git:_env_lookup",
                Args::new([env.clone(), text("PATHEXT")])
                    .with("case_insensitive", case_insensitive.clone()),
            )
            .await?,
        )
        .await?;
        let _unused = part_3;
        let pathext_val = part_4;
        if world.is_true(&has_path).await? {
            return call(
                world,
                "hermes_platform.resolver.git:LookupContext",
                Args::default()
                    .with(
                        "path",
                        if path_val.is_none() {
                            text("")
                        } else {
                            path_val.clone()
                        },
                    )
                    .with("pathext", pathext_val.clone()),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.git:LookupContext",
            Args::default()
                .with(
                    "path",
                    if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                        world.look_up("hermes_platform.resolver.git:ABSENT").await?
                    } else {
                        world.look_up("os:defpath").await?
                    },
                )
                .with("pathext", pathext_val.clone()),
        )
        .await
    })
}

/// `hermes_platform.resolver.git:_locate_git`
fn locate_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        let ctx = call(
            world,
            "hermes_platform.resolver.git:_lookup_context_for_env",
            Args::new([env.clone()]),
        )
        .await?;
        if cwd.is_none() || (equal(world, &world.look_up("os:name").await?, &text("nt")).await?) {
            let res = call(
                world,
                "hermes_platform.resolver.git:locate_command",
                Args::new([text("git"), ctx.clone()]),
            )
            .await?;
            return Ok(if world.is_true(&world.get(&res, "found").await?).await? {
                item(world, &world.get(&res, "command").await?, &Val::Int(0)).await?
            } else {
                Val::None
            });
        }
        let mut path = world.call(&ctx, "effective_path", Args::default()).await?;
        path = if path.is_none() {
            call(
                world,
                "os:environ.get",
                Args::new([text("PATH"), world.look_up("os:defpath").await?]),
            )
            .await?
        } else {
            path.clone()
        };
        if !world.is_true(&path).await? {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &path,
                    "split",
                    Args::new([world.look_up("os:pathsep").await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let candidate = call(
                world,
                "posixpath:join",
                Args::new([
                    call(world, "os:fspath", Args::new([cwd.clone()])).await?,
                    entry.clone(),
                    text("git"),
                ]),
            )
            .await?;
            if world
                .is_true(&call(world, "posixpath:isfile", Args::new([candidate.clone()])).await?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "os:access",
                            Args::new([candidate.clone(), world.look_up("os:X_OK").await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(candidate.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.resolver.git:_effective_developer_dir`
fn effective_developer_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let source = if env.is_none() {
            world.look_up("os:environ").await?
        } else {
            env.clone()
        };
        world
            .call(
                &{
                    let first_1 = world
                        .call(&source, "get", Args::new([text("DEVELOPER_DIR")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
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

/// `hermes_platform.resolver.git:_has_developer_git`
fn has_developer_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dev_dir = locals.take("dev_dir");
        if !world.is_true(&dev_dir).await? {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                dev_dir.clone(),
                call(
                    world,
                    "posixpath:join",
                    Args::new([dev_dir.clone(), text("Contents"), text("Developer")]),
                )
                .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let root = thing_2;
            let candidate = call(
                world,
                "posixpath:join",
                Args::new([root.clone(), text("usr"), text("bin"), text("git")]),
            )
            .await?;
            if world
                .is_true(&call(world, "posixpath:isfile", Args::new([candidate.clone()])).await?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "os:access",
                            Args::new([candidate.clone(), world.look_up("os:X_OK").await?]),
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

/// `hermes_platform.resolver.git:_probe_xcode_select_developer_dir`
fn probe_xcode_select_developer_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let xcode_select = locals.take("xcode_select");
        let timeout = locals.take("timeout");
        let mut proc = Val::None;
        let mut done_1 = block(async {
            proc = call(
                world,
                "subprocess:run",
                Args::new([list(vec![xcode_select.clone(), text("-p")])])
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("timeout", timeout.clone())
                    .with(
                        "env",
                        if !env.is_none() {
                            call(world, "builtins:dict", Args::new([env.clone()])).await?
                        } else {
                            Val::None
                        },
                    )
                    .with("check", Val::Bool(false)),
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
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
            return Ok(text(""));
        }
        world
            .call(
                &{
                    let first_3 = world.get(&proc, "stdout").await?;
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

/// `hermes_platform.resolver.git:_resolve_argv0_for_cwd`
fn resolve_argv0_for_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let cwd = locals.take("cwd");
        if cwd.is_none()
            || (equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
            || world
                .is_true(&call(world, "posixpath:isabs", Args::new([raw.clone()])).await?)
                .await?
        {
            return Ok(raw.clone());
        }
        call(
            world,
            "posixpath:join",
            Args::new([
                call(world, "os:fspath", Args::new([cwd.clone()])).await?,
                raw.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_platform.resolver.git:is_git_command`
fn is_git_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv0 = locals.take("argv0");
        let cwd = locals.take("cwd");
        if !world.is_true(&argv0).await? {
            return Ok(Val::Bool(false));
        }
        let raw = world
            .call(
                &call(world, "os:fspath", Args::new([argv0.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::Bool(false));
        }
        let base = call(world, "posixpath:basename", Args::new([raw.clone()])).await?;
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(
                contains(
                    world,
                    &set(world, vec![text("git"), text("git.exe")]).await?,
                    &world.call(&base, "lower", Args::default()).await?,
                )
                .await?,
            ));
        }
        if equal(world, &base, &text("git")).await? {
            return Ok(Val::Bool(true));
        }
        if (equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?)
            && ((contains(world, &raw, &world.look_up("os:sep").await?).await?)
                || (world.is_true(&world.look_up("os:altsep").await?).await?
                    && (contains(world, &raw, &world.look_up("os:altsep").await?).await?)))
        {
            return Ok(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "posixpath:realpath",
                        Args::new([call(
                            world,
                            "hermes_platform.resolver.git:_resolve_argv0_for_cwd",
                            Args::new([raw.clone(), cwd.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:realpath",
                        Args::new([world
                            .look_up("hermes_platform.resolver.git:APPLE_GIT_STUB")
                            .await?]),
                    )
                    .await?,
                )
                .await?,
            ));
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_platform.resolver.git:is_usable_git_executable`
fn is_usable_git_executable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let executable = locals.take("executable");
        let env = locals.shared("env");
        let cached = locals.take("cached");
        let platform = locals.take("platform");
        let apple_stub_path = locals.take("apple_stub_path");
        let developer_dir_probe = locals.take("developer_dir_probe");
        let cache = locals.take("cache");
        let now_fn = locals.take("now_fn");
        if !world.is_true(&executable).await? {
            return Ok(Val::Bool(false));
        }
        let eff_platform = if platform.is_none() {
            world.look_up("sys:platform").await?
        } else {
            platform.clone()
        };
        if !equal(world, &eff_platform, &text("darwin")).await? {
            return Ok(Val::Bool(true));
        }
        if !equal(
            world,
            &call(
                world,
                "posixpath:realpath",
                Args::new([call(world, "os:fspath", Args::new([executable.clone()])).await?]),
            )
            .await?,
            &call(
                world,
                "posixpath:realpath",
                Args::new([apple_stub_path.clone()]),
            )
            .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let dev_dir = call(
            world,
            "hermes_platform.resolver.git:_effective_developer_dir",
            Args::new([env.get()]),
        )
        .await?;
        if world.is_true(&dev_dir).await? {
            return call(
                world,
                "hermes_platform.resolver.git:_has_developer_git",
                Args::new([dev_dir.clone()]),
            )
            .await;
        }
        let probe = Shared::of({
            let first_1 = developer_dir_probe.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .look_up("hermes_platform.resolver.git:_probe_xcode_select_developer_dir")
                    .await?
            }
        });
        let active_cache = if cache.is_none() {
            world
                .look_up("hermes_platform.resolver.git:_CLT_CACHE")
                .await?
        } else {
            cache.clone()
        };
        world
            .call(
                &active_cache,
                "check",
                Args::new([world.closure(
                    "hermes_platform.resolver.git:is_usable_git_executable.<locals>.<lambda>",
                    &[],
                    is_usable_git_executable_lambda,
                    vec![],
                    &[("env", &env), ("probe", &probe)],
                )])
                .with("cached", cached.clone())
                .with("now_fn", now_fn.clone()),
            )
            .await
    })
}

/// `hermes_platform.resolver.git:is_usable_git_executable.<locals>.<lambda>`
fn is_usable_git_executable_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.shared("env");
        let probe = locals.shared("probe");
        Ok(call(
            world,
            "hermes_platform.resolver.git:_has_developer_git",
            Args::new([world
                .call(&probe.get(), "__call__", Args::new([env.get()]))
                .await?]),
        )
        .await?)
    })
}

/// `hermes_platform.resolver.git:inspect_git`
fn inspect_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        let cached = locals.take("cached");
        let platform = locals.take("platform");
        let apple_stub_path = locals.take("apple_stub_path");
        let developer_dir_probe = locals.take("developer_dir_probe");
        let cache = locals.take("cache");
        let now_fn = locals.take("now_fn");
        let hit = call(
            world,
            "hermes_platform.resolver.git:_locate_git",
            Args::new([env.clone(), cwd.clone()]),
        )
        .await?;
        if hit.is_none() {
            return call(
                world,
                "hermes_platform.resolver.git:GitResolution",
                Args::new([Val::None, text("missing"), Val::None]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_platform.resolver.git:is_usable_git_executable",
                    Args::new([hit.clone(), env.clone()])
                        .with("cached", cached.clone())
                        .with("platform", platform.clone())
                        .with("apple_stub_path", apple_stub_path.clone())
                        .with("developer_dir_probe", developer_dir_probe.clone())
                        .with("cache", cache.clone())
                        .with("now_fn", now_fn.clone()),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_platform.resolver.git:GitResolution",
                Args::new([hit.clone(), text("usable"), hit.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.resolver.git:GitResolution",
            Args::new([Val::None, text("clt_stub"), hit.clone()]),
        )
        .await
    })
}

/// `hermes_platform.resolver.git:resolve_usable_git`
fn resolve_usable_git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let cached = locals.take("cached");
        let platform = locals.take("platform");
        let apple_stub_path = locals.take("apple_stub_path");
        let developer_dir_probe = locals.take("developer_dir_probe");
        let cache = locals.take("cache");
        let now_fn = locals.take("now_fn");
        world
            .get(
                &call(
                    world,
                    "hermes_platform.resolver.git:inspect_git",
                    Args::new([env.clone()])
                        .with("cached", cached.clone())
                        .with("platform", platform.clone())
                        .with("apple_stub_path", apple_stub_path.clone())
                        .with("developer_dir_probe", developer_dir_probe.clone())
                        .with("cache", cache.clone())
                        .with("now_fn", now_fn.clone()),
                )
                .await?,
                "executable",
            )
            .await
    })
}

/// `hermes_platform.resolver.git:is_usable_git_command`
fn is_usable_git_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv0 = locals.take("argv0");
        let env = locals.take("env");
        let cwd = locals.take("cwd");
        let cached = locals.take("cached");
        if !world.is_true(&argv0).await? {
            return Ok(Val::Bool(false));
        }
        let raw = world
            .call(
                &call(world, "os:fspath", Args::new([argv0.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::Bool(false));
        }
        if (contains(world, &raw, &world.look_up("os:sep").await?).await?)
            || (world.is_true(&world.look_up("os:altsep").await?).await?
                && (contains(world, &raw, &world.look_up("os:altsep").await?).await?))
        {
            return call(
                world,
                "hermes_platform.resolver.git:is_usable_git_executable",
                Args::new([
                    call(
                        world,
                        "hermes_platform.resolver.git:_resolve_argv0_for_cwd",
                        Args::new([raw.clone(), cwd.clone()]),
                    )
                    .await?,
                    env.clone(),
                ])
                .with("cached", cached.clone()),
            )
            .await;
        }
        Ok(Val::Bool(
            !equal(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "hermes_platform.resolver.git:inspect_git",
                            Args::new([env.clone()])
                                .with("cwd", cwd.clone())
                                .with("cached", cached.clone()),
                        )
                        .await?,
                        "status",
                    )
                    .await?,
                &text("clt_stub"),
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_platform.resolver.git:GitResolution.usable",
        git_resolution_usable
    ),
    code!(
        "hermes_platform.resolver.git:_CltGitCache.__init__",
        clt_git_cache_init
    ),
    code!(
        "hermes_platform.resolver.git:_CltGitCache.clear",
        clt_git_cache_clear
    ),
    code!(
        "hermes_platform.resolver.git:_CltGitCache.check",
        clt_git_cache_check
    ),
    code!(
        "hermes_platform.resolver.git:_CltGitCache._read_cached",
        clt_git_cache_read_cached
    ),
    code!(
        "hermes_platform.resolver.git:clear_git_usability_cache",
        clear_git_usability_cache
    ),
    code!("hermes_platform.resolver.git:_env_lookup", env_lookup),
    code!(
        "hermes_platform.resolver.git:_lookup_context_for_env",
        lookup_context_for_env
    ),
    code!("hermes_platform.resolver.git:_locate_git", locate_git),
    code!(
        "hermes_platform.resolver.git:_effective_developer_dir",
        effective_developer_dir
    ),
    code!(
        "hermes_platform.resolver.git:_has_developer_git",
        has_developer_git
    ),
    code!(
        "hermes_platform.resolver.git:_probe_xcode_select_developer_dir",
        probe_xcode_select_developer_dir
    ),
    code!(
        "hermes_platform.resolver.git:_resolve_argv0_for_cwd",
        resolve_argv0_for_cwd
    ),
    code!(
        "hermes_platform.resolver.git:is_git_command",
        is_git_command
    ),
    code!(
        "hermes_platform.resolver.git:is_usable_git_executable",
        is_usable_git_executable
    ),
    code!("hermes_platform.resolver.git:inspect_git", inspect_git),
    code!(
        "hermes_platform.resolver.git:resolve_usable_git",
        resolve_usable_git
    ),
    code!(
        "hermes_platform.resolver.git:is_usable_git_command",
        is_usable_git_command
    ),
];
