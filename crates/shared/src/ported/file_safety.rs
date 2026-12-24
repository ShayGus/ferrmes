//! `agent.file_safety` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.file_safety:_constants_path`
fn constants_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let getter_name = locals.take("getter_name");
        let mut done_1 = block(async {
            let hermes_constants = world.look_up("hermes_constants").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([hermes_constants.clone(), getter_name.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.file_safety:Path",
                            Args::new([call(
                                world,
                                "posixpath:expanduser",
                                Args::new([text("~/.hermes")]),
                            )
                            .await?]),
                        )
                        .await?,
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
        Ok(Val::None)
    })
}

/// `agent.file_safety:_hermes_home_path`
fn hermes_home_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "agent.file_safety:_constants_path",
            Args::new([text("get_hermes_home")]),
        )
        .await
    })
}

/// `agent.file_safety:_hermes_root_path`
fn hermes_root_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "agent.file_safety:_constants_path",
            Args::new([text("get_default_hermes_root")]),
        )
        .await
    })
}

/// `agent.file_safety:_profile_homes`
fn profile_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "agent.file_safety:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.file_safety:_resolve_each",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &call(
                                            world,
                                            "agent.file_safety:_hermes_root_path",
                                            Args::default(),
                                        )
                                        .await?,
                                        &text("profiles"),
                                    )
                                    .await?,
                                    "iterdir",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            if !(world
                                .is_true(&world.call(&p, "is_dir", Args::default()).await?)
                                .await?)
                            {
                                continue;
                            }
                            all_3.push(p.clone());
                        }
                        all_3
                    })]),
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
        Ok(list(vec![]))
    })
}

/// `agent.file_safety:_credential_store_dirs`
fn credential_store_dirs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        all_1.extend(
                            world
                                .items(
                                    &call(world, "agent.file_safety:_hermes_dirs", Args::default())
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "agent.file_safety:_profile_homes",
                                        Args::default(),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_1
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.file_safety:deny_key`
fn deny_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let text_ = call(world, "os:fspath", Args::new([path.clone()])).await?;
        Ok(
            if contains(
                world,
                &Val::tuple([text("darwin"), text("win32")]),
                &call(world, "agent.file_safety:os_family", Args::default()).await?,
            )
            .await?
            {
                world.call(&text_, "casefold", Args::default()).await?
            } else {
                text_.clone()
            },
        )
    })
}

/// `agent.file_safety:deny_path_under`
fn deny_path_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let base = locals.take("base");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "agent.file_safety:deny_key",
                    Args::new([resolved.clone()]),
                )
                .await?,
                call(
                    world,
                    "agent.file_safety:deny_key",
                    Args::new([base.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let target = part_1;
        let root = part_2;
        Ok({
            let first_3 = Val::Bool(equal(world, &target, &root).await?);
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &target,
                        "startswith",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world
                                .call(&root, "rstrip", Args::new([world.look_up("os:sep").await?]))
                                .await?,
                            &world.look_up("os:sep").await?,
                        )
                        .await?]),
                    )
                    .await?
            }
        })
    })
}

/// `agent.file_safety:is_pseudo_filesystem_write_path`
fn is_pseudo_filesystem_write_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let raw = call(world, "builtins:str", Args::new([path.clone()])).await?;
        if !(world
            .is_true(
                &world
                    .call(&raw, "startswith", Args::new([text("/")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let normalized = op(
            world,
            Op::Add,
            &text("/"),
            &world
                .call(
                    &call(world, "posixpath:normpath", Args::new([raw.clone()])).await?,
                    "lstrip",
                    Args::new([text("/")]),
                )
                .await?,
        )
        .await?;
        if (equal(
            world,
            &normalized,
            &world.look_up("agent.file_safety:_DEV_SCRATCH_ROOT").await?,
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &normalized,
                            "startswith",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.look_up("agent.file_safety:_DEV_SCRATCH_ROOT").await?,
                                &text("/"),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let key = call(
            world,
            "agent.file_safety:deny_key",
            Args::new([normalized.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("agent.file_safety:_PSEUDO_FILESYSTEM_WRITE_ROOTS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let root = thing_4;
                if ((equal(
                    world,
                    &key,
                    &call(
                        world,
                        "agent.file_safety:deny_key",
                        Args::new([root.clone()]),
                    )
                    .await?,
                )
                .await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &key,
                                    "startswith",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &call(
                                            world,
                                            "agent.file_safety:deny_key",
                                            Args::new([root.clone()]),
                                        )
                                        .await?,
                                        &text("/"),
                                    )
                                    .await?]),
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

/// `agent.file_safety:_is_under`
fn is_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let base = locals.take("base");
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    call(world, "os:fspath", Args::new([resolved.clone()])).await?,
                    call(world, "os:fspath", Args::new([base.clone()])).await?,
                ]),
            )
            .await?;
            let path_str = part_2;
            let root_str = part_3;
            if !world.is_true(&path_str).await? || !world.is_true(&root_str).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let target = call(
                world,
                "agent.file_safety:Path",
                Args::new([
                    call(world, "posixpath:normpath", Args::new([path_str.clone()])).await?,
                ]),
            )
            .await?;
            let root = call(
                world,
                "agent.file_safety:Path",
                Args::new([
                    call(world, "posixpath:normpath", Args::new([root_str.clone()])).await?,
                ]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(
                !contains(
                    world,
                    &world
                        .get(
                            &world
                                .call(&target, "relative_to", Args::new([root.clone()]))
                                .await?,
                            "parts",
                        )
                        .await?,
                    &text(".."),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:TypeError")?,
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
        Ok(Val::None)
    })
}

/// `agent.file_safety:_resolve_target`
fn resolve_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let sandbox_lexical_path = world
            .look_up("terminal_backends.hosted_scope:sandbox_lexical_path")
            .await?;
        path = call(
            world,
            "agent.file_safety:local_drive_spelling",
            Args::new([path.clone()]),
        )
        .await?;
        let mut lexical = Val::None;
        if !{
            lexical = world
                .call(&sandbox_lexical_path, "__call__", Args::new([path.clone()]))
                .await?;
            lexical.clone()
        }
        .is_none()
        {
            return call(
                world,
                "agent.file_safety:Path",
                Args::new([lexical.clone()]),
            )
            .await;
        }
        let scope_1 = call(
            world,
            "agent.file_safety:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:RuntimeError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "agent.file_safety:Path",
                            Args::new([call(
                                world,
                                "posixpath:expanduser",
                                Args::new([
                                    call(world, "builtins:str", Args::new([path.clone()])).await?
                                ]),
                            )
                            .await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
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

/// `agent.file_safety:_guard_homes`
fn guard_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let homes = set(
            world,
            vec![call(world, "posixpath:expanduser", Args::new([text("~")])).await?],
        )
        .await?;
        let scope_1 = call(
            world,
            "agent.file_safety:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let get_real_home = world.look_up("hermes_constants:get_real_home").await?;
            let get_subprocess_home = world
                .look_up("hermes_constants:get_subprocess_home")
                .await?;
            let profile_home_path = world.look_up("hermes_constants:_profile_home_path").await?;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world
                        .call(&get_real_home, "__call__", Args::default())
                        .await?,
                    world
                        .call(&get_subprocess_home, "__call__", Args::default())
                        .await?,
                    world
                        .call(&profile_home_path, "__call__", Args::default())
                        .await?,
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let candidate = thing_4;
                if world.is_true(&candidate).await? {
                    world
                        .call(
                            &homes,
                            "add",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([candidate.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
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
        let raw = call(world, "builtins:str", Args::new([path.clone()])).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([raw.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&raw, "startswith", Args::new([text("~")]))
                        .await?,
                )
                .await?
            && (!contains(world, &text("/\\"), &item(world, &raw, &Val::Int(1)).await?).await?)
        {
            let name = item(
                world,
                &world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &raw,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                    "split",
                                    Args::new([text("/"), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "split",
                        Args::new([text("\\"), Val::Int(1)]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            let expanded = call(
                world,
                "posixpath:expanduser",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("~");
                    shown_5 += &shown(world, &name, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&expanded, "startswith", Args::new([text("~")]))
                        .await?,
                )
                .await?)
            {
                world
                    .call(&homes, "add", Args::new([expanded.clone()]))
                    .await?;
            }
        }
        set(world, {
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &homes).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let h = thing_8;
                all_6.push(call(world, "posixpath:realpath", Args::new([h.clone()])).await?);
            }
            all_6
        })
        .await
    })
}

/// `agent.file_safety:_homes_and_resolved`
fn homes_and_resolved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let sandbox_lexical_path = world
            .look_up("terminal_backends.hosted_scope:sandbox_lexical_path")
            .await?;
        let lexical = world
            .call(&sandbox_lexical_path, "__call__", Args::new([path.clone()]))
            .await?;
        Ok(Val::tuple([
            call(
                world,
                "agent.file_safety:_guard_homes",
                Args::new([path.clone()]),
            )
            .await?,
            if !lexical.is_none() {
                lexical.clone()
            } else {
                call(
                    world,
                    "posixpath:realpath",
                    Args::new([call(
                        world,
                        "posixpath:expanduser",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                    )
                    .await?]),
                )
                .await?
            },
        ]))
    })
}

/// `agent.file_safety:is_nt_namespace_path`
fn is_nt_namespace_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let s = world
            .call(
                &call(world, "builtins:str", Args::new([path.clone()])).await?,
                "replace",
                Args::new([text("/"), text("\\")]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&s, "startswith", Args::new([text("\\??\\")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(&s, "startswith", Args::new([text("\\\\.\\")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(&s, "startswith", Args::new([text("\\\\?\\")]))
                    .await?,
            )
            .await?
        {
            let rest = item(
                world,
                &s,
                &slice(world, Val::Int(4), Val::None, Val::None).await?,
            )
            .await?;
            let upper = world.call(&rest, "upper", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&upper, "startswith", Args::new([text("UNC\\")]))
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(&upper, "startswith", Args::new([text("GLOBALROOT\\")]))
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

/// `agent.file_safety:_this_computer_name`
fn this_computer_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "agent.file_safety:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &call(world, "socket:gethostname", Args::default()).await?,
                                    "split",
                                    Args::new([text("."), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "lower",
                        Args::default(),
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
        Ok(text(""))
    })
}

/// `agent.file_safety:_is_loopback_share_host`
fn is_loopback_share_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut host = locals.take("host");
        host = world
            .call(
                &world.call(&host, "rstrip", Args::new([text(".")])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world
                .look_up("agent.file_safety:_LOOPBACK_SHARE_HOSTS")
                .await?,
            &host,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let scope_1 = call(
            world,
            "agent.file_safety:suppress",
            Args::new([world.name("builtins:ValueError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &call(world, "ipaddress:ip_address", Args::new([host.clone()])).await?,
                        "is_loopback",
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
        Ok({
            let first_3 = call(world, "builtins:bool", Args::new([host.clone()])).await?;
            if world.is_true(&first_3).await? {
                Val::Bool(
                    equal(
                        world,
                        &item(
                            world,
                            &world
                                .call(&host, "split", Args::new([text("."), Val::Int(1)]))
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        &call(
                            world,
                            "agent.file_safety:_this_computer_name",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?,
                )
            } else {
                first_3
            }
        })
    })
}

/// `agent.file_safety:local_drive_spelling`
fn local_drive_spelling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(path.clone());
        }
        let s = world
            .call(
                &call(world, "builtins:str", Args::new([path.clone()])).await?,
                "replace",
                Args::new([text("/"), text("\\")]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&s, "startswith", Args::new([text("\\\\?\\")]))
                    .await?,
            )
            .await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &Val::Int(6),
                std::cmp::Ordering::is_ge,
            )
            .await?)
            && (equal(world, &item(world, &s, &Val::Int(5)).await?, &text(":")).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &s, &Val::Int(4)).await?,
                            "isalpha",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return item(
                world,
                &s,
                &slice(world, Val::Int(4), Val::None, Val::None).await?,
            )
            .await;
        }
        let share = world
            .call(
                &world.look_up("agent.file_safety:_ADMIN_SHARE").await?,
                "match",
                Args::new([s.clone()]),
            )
            .await?;
        if world.is_true(&share).await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.file_safety:_is_loopback_share_host",
                        Args::new([item(world, &share, &text("host")).await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 +=
                    &shown(world, &item(world, &share, &text("drive")).await?, ' ', "").await?;
                shown_1.push_str(":");
                shown_1 += &shown(
                    world,
                    &{
                        let first_2 = item(world, &share, &text("rest")).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world.look_up("os:sep").await?
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            });
        }
        Ok(path.clone())
    })
}

/// `agent.file_safety:get_nt_namespace_error`
fn get_nt_namespace_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let verb = locals.take("verb");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.file_safety:is_nt_namespace_path",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &verb, ' ', "").await?;
            shown_1.push_str(" denied: '");
            shown_1 += &shown(world, &path, ' ', "").await?;
            shown_1.push_str("' uses a Windows NT/device namespace prefix (\\??\\, \\\\.\\, \\\\?\\UNC\\, or GLOBALROOT). These paths bypass normal path normalization and can trigger outbound SMB authentication (NTLM credential leak) merely by being resolved. Use a normal absolute path instead.");
            Val::from(shown_1)
        })
    })
}

/// `agent.file_safety:build_write_denied_paths`
fn build_write_denied_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let home_files = Val::tuple({
            let mut all_1 = Vec::new();
            all_1.push(Val::tuple([text(".ssh"), text("authorized_keys")]));
            all_1.push(Val::tuple([text(".ssh"), text("id_rsa")]));
            all_1.push(Val::tuple([text(".ssh"), text("id_ed25519")]));
            all_1.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(
                                    world,
                                    &world
                                        .look_up("agent.file_safety:HOME_CREDENTIAL_FILES")
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let name = thing_4;
                                    all_2.push(Val::tuple([name.clone()]));
                                }
                                all_2
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_1
        });
        let hermes_files = Val::tuple({
            let mut all_5 = Vec::new();
            all_5.extend(
                world
                    .items(&world.look_up("agent.file_safety:HOME_ENV_FILES").await?)
                    .await?,
            );
            all_5.push(text(".anthropic_oauth.json"));
            all_5.push(
                call(
                    world,
                    "posixpath:join",
                    Args::new([text("auth"), text("google_oauth.json")]),
                )
                .await?,
            );
            all_5.extend(
                world
                    .items(
                        &world
                            .look_up("agent.file_safety:GOOGLE_WORKSPACE_CREDENTIAL_FILES")
                            .await?,
                    )
                    .await?,
            );
            all_5.extend(
                world
                    .items(
                        &world
                            .look_up("agent.file_safety:SECRET_CACHE_STORES")
                            .await?,
                    )
                    .await?,
            );
            all_5.push(world.look_up("agent.file_safety:PROXY_TOKEN_FILE").await?);
            all_5
        });
        let paths = list({
            let mut all_6 = Vec::new();
            all_6.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &home_files).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let f = thing_9;
                                    all_7.push(
                                        call(
                                            world,
                                            "posixpath:join",
                                            Args::new([home.clone()]).all(&f, world).await?,
                                        )
                                        .await?,
                                    );
                                }
                                all_7
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_6.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_10 = Vec::new();
                                let mut each_11 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "agent.file_safety:_credential_store_dirs",
                                        Args::default(),
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_12) = each_11.next(world).await? {
                                    let base = thing_12;
                                    let mut each_13 = Each::of(world, &hermes_files).await?;
                                    while let Some(thing_14) = each_13.next(world).await? {
                                        let f = thing_14;
                                        all_10.push(
                                            call(
                                                world,
                                                "builtins:str",
                                                Args::new([op(world, Op::Div, &base, &f).await?]),
                                            )
                                            .await?,
                                        );
                                    }
                                }
                                all_10
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_6.push(text("/etc/sudoers"));
            all_6.push(text("/etc/passwd"));
            all_6.push(text("/etc/shadow"));
            all_6
        });
        set(world, {
            let mut all_15 = Vec::new();
            let mut each_16 = Each::of(world, &paths).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let p = thing_17;
                all_15.push(call(world, "posixpath:realpath", Args::new([p.clone()])).await?);
            }
            all_15
        })
        .await
    })
}

/// `agent.file_safety:is_credential_name`
fn is_credential_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let fnmatch = world.look_up("fnmatch").await?;
        let folded = world.call(&name, "casefold", Args::default()).await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("agent.file_safety:CREDENTIAL_NAME_GLOBS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let glob = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(
                                &fnmatch,
                                "fnmatchcase",
                                Args::new([folded.clone(), glob.clone()]),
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

/// `agent.file_safety:credential_locations`
fn credential_locations(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.file_safety:resolved_home_credential_stores",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let files = part_1;
        let dirs = part_2;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "agent.file_safety:_credential_store_dirs",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let home = thing_4;
            world
                .call(
                    &files,
                    "update",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(
                            world,
                            &world
                                .look_up("agent.file_safety:_CREDENTIAL_FILE_NAMES")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let name = thing_7;
                            all_5.push(
                                call(
                                    world,
                                    "posixpath:realpath",
                                    Args::new([op(world, Op::Div, &home, &name).await?]),
                                )
                                .await?,
                            );
                        }
                        all_5
                    })]),
                )
                .await?;
            world
                .call(
                    &dirs,
                    "extend",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &world.look_up("agent.file_safety:_READ_DENIED_DIRS").await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let entry = thing_10;
                            all_8.push(
                                call(
                                    world,
                                    "posixpath:realpath",
                                    Args::new([op(
                                        world,
                                        Op::Div,
                                        &home,
                                        &item(world, &entry, &Val::Int(0)).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_8
                    })]),
                )
                .await?;
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:frozenset",
                Args::new([call(
                    world,
                    "builtins:map",
                    Args::new([
                        world.look_up("agent.file_safety:deny_key").await?,
                        files.clone(),
                    ]),
                )
                .await?]),
            )
            .await?,
            call(
                world,
                "builtins:tuple",
                Args::new([call(
                    world,
                    "builtins:map",
                    Args::new([
                        world.look_up("agent.file_safety:deny_key").await?,
                        dirs.clone(),
                    ]),
                )
                .await?]),
            )
            .await?,
        ]))
    })
}

/// `agent.file_safety:is_broad_root`
fn is_broad_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        Ok(Val::Bool(
            (equal(
                world,
                &call(world, "posixpath:dirname", Args::new([resolved.clone()])).await?,
                &resolved,
            )
            .await?)
                || (contains(
                    world,
                    &call(world, "agent.file_safety:_guard_homes", Args::default()).await?,
                    &resolved,
                )
                .await?),
        ))
    })
}

/// `agent.file_safety:hermes_credential_homes`
fn hermes_credential_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "agent.file_safety:_credential_store_dirs",
            Args::default(),
        )
        .await
    })
}

/// `agent.file_safety:resolved_home_credential_stores`
fn resolved_home_credential_stores(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let files = call(world, "builtins:set", Args::default()).await?;
        let dirs = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(world, "agent.file_safety:_guard_homes", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let home = thing_2;
            world
                .call(
                    &files,
                    "update",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &world
                                .look_up("agent.file_safety:HOME_CREDENTIAL_FILES")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let name = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "posixpath:realpath",
                                    Args::new([call(
                                        world,
                                        "posixpath:join",
                                        Args::new([home.clone(), name.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?;
            world
                .call(
                    &dirs,
                    "extend",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .look_up("agent.file_safety:HOME_CREDENTIAL_DIRS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let d = thing_8;
                            all_6.push(
                                call(
                                    world,
                                    "posixpath:realpath",
                                    Args::new([call(
                                        world,
                                        "posixpath:join",
                                        Args::new([home.clone()])
                                            .all(
                                                &world
                                                    .call(&d, "split", Args::new([text("/")]))
                                                    .await?,
                                                world,
                                            )
                                            .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_6
                    })]),
                )
                .await?;
        }
        Ok(Val::tuple([files.clone(), dirs.clone()]))
    })
}

/// `agent.file_safety:build_write_denied_prefixes`
fn build_write_denied_prefixes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let paths = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(
                                    world,
                                    &world
                                        .look_up("agent.file_safety:HOME_CREDENTIAL_DIRS")
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let d = thing_4;
                                    all_2.push(
                                        call(
                                            world,
                                            "posixpath:join",
                                            Args::new([home.clone()])
                                                .all(
                                                    &world
                                                        .call(&d, "split", Args::new([text("/")]))
                                                        .await?,
                                                    world,
                                                )
                                                .await?,
                                        )
                                        .await?,
                                    );
                                }
                                all_2
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_1.push(text("/etc/sudoers.d"));
            all_1.push(text("/etc/systemd"));
            all_1
        });
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &paths).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let p = thing_7;
                all_5.push(
                    op(
                        world,
                        Op::Add,
                        &call(world, "posixpath:realpath", Args::new([p.clone()])).await?,
                        &world.look_up("os:sep").await?,
                    )
                    .await?,
                );
            }
            all_5
        }))
    })
}

/// `agent.file_safety:get_safe_write_roots`
fn get_safe_write_roots(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let roots = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:filter",
                Args::new([
                    Val::None,
                    world
                        .call(
                            &call(
                                world,
                                "os:getenv",
                                Args::new([text("HERMES_WRITE_SAFE_ROOT"), text("")]),
                            )
                            .await?,
                            "split",
                            Args::new([world.look_up("os:pathsep").await?]),
                        )
                        .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let scope_3 = call(
                world,
                "agent.file_safety:suppress",
                Args::new([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &roots,
                        "add",
                        Args::new([call(
                            world,
                            "posixpath:realpath",
                            Args::new([call(
                                world,
                                "posixpath:expanduser",
                                Args::new([path.clone()]),
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(roots.clone())
    })
}

/// `agent.file_safety:_approval_paths_by_key`
fn approval_paths_by_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let paths = {
            let new_1 = NewDict::default();
            new_1.put(
                call(
                    world,
                    "posixpath:realpath",
                    Args::new([call(
                        world,
                        "posixpath:join",
                        Args::new([home.clone(), text(".ssh"), text("config")]),
                    )
                    .await?]),
                )
                .await?,
                text("ssh_config_write"),
            );
            new_1.done()
        };
        world
            .call(
                &paths,
                "update",
                Args::new([{
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(
                        world,
                        &world.look_up("agent.file_safety:SHELL_RC_FILES").await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let name = thing_4;
                        new_2.put(
                            call(
                                world,
                                "posixpath:realpath",
                                Args::new([call(
                                    world,
                                    "posixpath:join",
                                    Args::new([home.clone(), name.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                            text("shell_rc_write"),
                        );
                    }
                    new_2.done()
                }]),
            )
            .await?;
        Ok(paths.clone())
    })
}

/// `agent.file_safety:_classify_write_denial`
fn classify_write_denial(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let entry = locals.take("entry");
        if world
            .is_true(
                &call(
                    world,
                    "agent.file_safety:is_nt_namespace_path",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("nt_namespace"));
        }
        path = call(
            world,
            "agent.file_safety:local_drive_spelling",
            Args::new([path.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.file_safety:is_pseudo_filesystem_write_path",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([path.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("device"));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.file_safety:_homes_and_resolved",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let homes = part_1;
        let resolved = part_2;
        let is_protected_path = world
            .look_up("agent.runtime_self_protection:is_protected_path")
            .await?;
        let split_entry = world
            .look_up("agent.runtime_self_protection:split_entry")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_protected_path, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?
            || (world.is_true(&entry).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &is_protected_path,
                                "__call__",
                                Args::new([path.clone()]).with("follow", Val::Bool(false)),
                            )
                            .await?,
                    )
                    .await?)
        {
            return Ok(text("credential"));
        }
        let denial = call(
            world,
            "agent.file_safety:_classify_resolved_write_denial",
            Args::new([homes.clone(), resolved.clone()]),
        )
        .await?;
        if world.is_true(&denial).await? || !world.is_true(&entry).await? {
            return Ok(denial.clone());
        }
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &split_entry,
                    "__call__",
                    Args::new([call(
                        world,
                        "posixpath:expanduser",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                    )
                    .await?]),
                )
                .await?,
        )
        .await?;
        let parent = part_3;
        let leaf = part_4;
        let sandbox_lexical_path = world
            .look_up("terminal_backends.hosted_scope:sandbox_lexical_path")
            .await?;
        let lexical_parent = world
            .call(
                &sandbox_lexical_path,
                "__call__",
                Args::new([{
                    let first_5 = parent.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text(".")
                    }
                }]),
            )
            .await?;
        let entry_path = call(
            world,
            "posixpath:join",
            Args::new([
                if !lexical_parent.is_none() {
                    lexical_parent.clone()
                } else {
                    call(
                        world,
                        "posixpath:realpath",
                        Args::new([{
                            let first_6 = parent.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text(".")
                            }
                        }]),
                    )
                    .await?
                },
                leaf.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "agent.file_safety:_classify_resolved_write_denial",
            Args::new([homes.clone(), entry_path.clone()]),
        )
        .await
    })
}

/// `agent.file_safety:_classify_resolved_write_denial`
fn classify_resolved_write_denial(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = locals.take("homes");
        let resolved = locals.take("resolved");
        if world
            .is_true(
                &call(
                    world,
                    "agent.file_safety:is_pseudo_filesystem_write_path",
                    Args::new([resolved.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("device"));
        }
        let key = call(
            world,
            "agent.file_safety:deny_key",
            Args::new([resolved.clone()]),
        )
        .await?;
        let ssh_configs = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &homes).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let home = thing_3;
                all_1.push(
                    call(
                        world,
                        "agent.file_safety:deny_key",
                        Args::new([call(
                            world,
                            "posixpath:realpath",
                            Args::new([call(
                                world,
                                "posixpath:join",
                                Args::new([home.clone(), text(".ssh"), text("config")]),
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        if (!contains(world, &ssh_configs, &key).await?) && {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &homes).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let home = thing_7;
                if ((contains(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world.look_up("agent.file_safety:deny_key").await?,
                            call(
                                world,
                                "agent.file_safety:build_write_denied_paths",
                                Args::new([home.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    &key,
                )
                .await?)
                    || {
                        let mut found_8 = false;
                        let mut each_10 = Each::of(
                            world,
                            &call(
                                world,
                                "agent.file_safety:build_write_denied_prefixes",
                                Args::new([home.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        'search_9: while let Some(thing_11) = each_10.next(world).await? {
                            let prefix = thing_11;
                            if (world
                                .is_true(
                                    &world
                                        .call(
                                            &key,
                                            "startswith",
                                            Args::new([call(
                                                world,
                                                "agent.file_safety:deny_key",
                                                Args::new([prefix.clone()]),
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
                    })
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(text("credential"));
        }
        let mut sub = Val::None;
        let mut each_12 = Each::of(
            world,
            &call(
                world,
                "agent.file_safety:_credential_store_dirs",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let base = thing_13;
            let mut each_14 = Each::of(
                world,
                &world
                    .look_up("agent.file_safety:HERMES_PROTECTED_SUBPATHS")
                    .await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                sub = thing_15;
                let scope_16 = call(
                    world,
                    "agent.file_safety:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_16).await?;
                let done_17 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "agent.file_safety:deny_path_under",
                                Args::new([
                                    resolved.clone(),
                                    call(
                                        world,
                                        "posixpath:realpath",
                                        Args::new([call(
                                            world,
                                            "posixpath:join",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([base.clone()]),
                                            )
                                            .await?])
                                            .all(
                                                &world
                                                    .call(&sub, "split", Args::new([text("/")]))
                                                    .await?,
                                                world,
                                            )
                                            .await?,
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(text("credential")));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_16, done_17).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        let safe_roots = call(
            world,
            "agent.file_safety:get_safe_write_roots",
            Args::default(),
        )
        .await?;
        if world.is_true(&safe_roots).await?
            && !({
                let mut found_18 = false;
                let mut each_20 = Each::of(world, &safe_roots).await?;
                'search_19: while let Some(thing_21) = each_20.next(world).await? {
                    let root = thing_21;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "agent.file_safety:_is_under",
                                Args::new([resolved.clone(), root.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_18 = true;
                        break 'search_19;
                    }
                }
                found_18
            })
        {
            return Ok(text("safe_root"));
        }
        Ok(Val::None)
    })
}

/// `agent.file_safety:is_write_denied`
fn is_write_denied(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(Val::Bool(
            !call(
                world,
                "agent.file_safety:_classify_write_denial",
                Args::new([path.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `agent.file_safety:get_write_denied_error`
fn get_write_denied_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let verb = locals.take("verb");
        let entry = locals.take("entry");
        let denial = call(
            world,
            "agent.file_safety:_classify_write_denial",
            Args::new([path.clone()]).with("entry", entry.clone()),
        )
        .await?;
        if equal(world, &denial, &text("safe_root")).await? {
            let roots_display = call(
                world,
                "os:pathsep.join",
                Args::new([call(
                    world,
                    "builtins:sorted",
                    Args::new([call(
                        world,
                        "agent.file_safety:get_safe_write_roots",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &verb, ' ', "").await?;
                shown_1.push_str(" denied: '");
                shown_1 += &shown(world, &path, ' ', "").await?;
                shown_1.push_str("' is outside HERMES_WRITE_SAFE_ROOT (");
                shown_1 += &shown(world, &roots_display, ' ', "").await?;
                shown_1.push_str("). Unset the variable or add this path's directory prefix.");
                Val::from(shown_1)
            });
        }
        if equal(world, &denial, &text("nt_namespace")).await? {
            return call(
                world,
                "agent.file_safety:get_nt_namespace_error",
                Args::new([path.clone()]).with("verb", verb.clone()),
            )
            .await;
        }
        if equal(world, &denial, &text("device")).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &verb, ' ', "").await?;
                shown_2.push_str(" denied: '");
                shown_2 += &shown(world, &path, ' ', "").await?;
                shown_2.push_str("' is a device or kernel pseudo-filesystem path.");
                Val::from(shown_2)
            });
        }
        Ok(if world.is_true(&denial).await? {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &verb, ' ', "").await?;
                shown_3.push_str(" denied: '");
                shown_3 += &shown(world, &path, ' ', "").await?;
                shown_3.push_str("' is a protected system/credential file.");
                Val::from(shown_3)
            }
        } else {
            Val::None
        })
    })
}

/// `agent.file_safety:is_write_approval_required`
fn is_write_approval_required(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(Val::Bool(
            !call(
                world,
                "agent.file_safety:write_approval_key",
                Args::new([path.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `agent.file_safety:write_approval_key`
fn write_approval_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.file_safety:_homes_and_resolved",
                Args::new([call(
                    world,
                    "agent.file_safety:local_drive_spelling",
                    Args::new([path.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        let homes = part_1;
        let resolved = part_2;
        let key = call(
            world,
            "agent.file_safety:deny_key",
            Args::new([resolved.clone()]),
        )
        .await?;
        Ok({
            let mut found_3 = None;
            let mut each_5 = Each::of(world, &homes).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let home = thing_6;
                let mut each_7 = Each::of(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "agent.file_safety:_approval_paths_by_key",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let p = part_9;
                    let k = part_10;
                    if !(equal(
                        world,
                        &call(world, "agent.file_safety:deny_key", Args::new([p.clone()])).await?,
                        &key,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_3 = Some(k.clone());
                    break 'search_4;
                }
            }
            match found_3 {
                Some(found_3) => found_3,
                None => Val::None,
            }
        })
    })
}

/// `agent.file_safety:is_blocked_device_path`
fn is_blocked_device_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let normalized = call(world, "posixpath:normpath", Args::new([path.clone()])).await?;
        if contains(
            world,
            &world
                .look_up("agent.file_safety:_BLOCKED_DEVICE_PATHS")
                .await?,
            &normalized,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_1 = world
                .call(&normalized, "startswith", Args::new([text("/proc/")]))
                .await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &normalized,
                        "endswith",
                        Args::new([world
                            .look_up("agent.file_safety:_BLOCKED_PROC_SUFFIXES")
                            .await?]),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `agent.file_safety:is_project_env_basename`
fn is_project_env_basename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("agent.file_safety:_BLOCKED_PROJECT_ENV_BASENAMES")
                    .await?,
                &world.call(&name, "casefold", Args::default()).await?,
            )
            .await?,
        ))
    })
}

/// `agent.file_safety:get_read_block_error`
fn get_read_block_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let nt_error = call(
            world,
            "agent.file_safety:get_nt_namespace_error",
            Args::new([path.clone()]).with("verb", text("Read")),
        )
        .await?;
        if world.is_true(&nt_error).await? {
            return Ok(nt_error.clone());
        }
        let sandbox_lexical_path = world
            .look_up("terminal_backends.hosted_scope:sandbox_lexical_path")
            .await?;
        let local = call(
            world,
            "agent.file_safety:local_drive_spelling",
            Args::new([path.clone()]),
        )
        .await?;
        let lexical = world
            .call(
                &sandbox_lexical_path,
                "__call__",
                Args::new([local.clone()]),
            )
            .await?;
        let resolved = if !lexical.is_none() {
            call(
                world,
                "agent.file_safety:Path",
                Args::new([lexical.clone()]),
            )
            .await?
        } else {
            world
                .call(
                    &world
                        .call(
                            &call(world, "agent.file_safety:Path", Args::new([local.clone()]))
                                .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        };
        let hermes_dirs = call(
            world,
            "agent.file_safety:_credential_store_dirs",
            Args::default(),
        )
        .await?;
        let mut reason = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "agent.file_safety:is_blocked_device_path",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([local.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "agent.file_safety:is_blocked_device_path",
                        Args::new([
                            call(world, "builtins:str", Args::new([resolved.clone()])).await?
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            reason = op(world, Op::Add, &text("is a device or process file: reading it can hang or leak process state (environment, command line, memory layout)."), &world.look_up("agent.file_safety:_DID_SUFFIX").await?).await?;
        } else if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &hermes_dirs).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let hd = thing_4;
                if (world
                    .is_true(
                        &call(
                            world,
                            "agent.file_safety:deny_path_under",
                            Args::new([
                                resolved.clone(),
                                op(
                                    world,
                                    Op::Div,
                                    &op(world, Op::Div, &hd, &text("skills")).await?,
                                    &text(".hub"),
                                )
                                .await?,
                            ]),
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
            reason = text(
                "is an internal Hermes cache file and cannot be read directly to prevent prompt injection. Use the skills_list or skill_view tools instead.",
            );
        } else if {
            let mut found_5 = false;
            let mut each_7 = Each::of(
                world,
                &world
                    .look_up("agent.file_safety:_CREDENTIAL_FILE_NAMES")
                    .await?,
            )
            .await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let name = thing_8;
                if (contains(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world.look_up("agent.file_safety:deny_key").await?,
                            call(
                                world,
                                "agent.file_safety:_resolve_each",
                                Args::new([list({
                                    let mut all_9 = Vec::new();
                                    let mut each_10 = Each::of(world, &hermes_dirs).await?;
                                    while let Some(thing_11) = each_10.next(world).await? {
                                        let hd = thing_11;
                                        all_9.push(op(world, Op::Div, &hd, &name).await?);
                                    }
                                    all_9
                                })]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    &call(
                        world,
                        "agent.file_safety:deny_key",
                        Args::new([resolved.clone()]),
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
            reason = op(world, Op::Add, &text("is a Hermes credential store and cannot be read directly. Provider tools consume these credentials through internal channels."), &world.look_up("agent.file_safety:_DID_SUFFIX").await?).await?;
        } else {
            let mut blocked_dir = Val::None;
            let mut each_12 = Each::of(
                world,
                &world.look_up("agent.file_safety:_READ_DENIED_DIRS").await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15, part_16] = unpack(world, &thing_13).await?;
                let subdir = part_14;
                let dir_msg = part_15;
                let file_msg = part_16;
                let mut each_17 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.file_safety:_resolve_each",
                        Args::new([list({
                            let mut all_19 = Vec::new();
                            let mut each_20 = Each::of(world, &hermes_dirs).await?;
                            while let Some(thing_21) = each_20.next(world).await? {
                                let hd = thing_21;
                                all_19.push(op(world, Op::Div, &hd, &subdir).await?);
                            }
                            all_19
                        })]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_18) = each_17.next(world).await? {
                    blocked_dir = thing_18;
                    if world
                        .is_true(
                            &call(
                                world,
                                "agent.file_safety:deny_path_under",
                                Args::new([resolved.clone(), blocked_dir.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        reason = op(
                            world,
                            Op::Add,
                            &if equal(
                                world,
                                &call(
                                    world,
                                    "agent.file_safety:deny_key",
                                    Args::new([resolved.clone()]),
                                )
                                .await?,
                                &call(
                                    world,
                                    "agent.file_safety:deny_key",
                                    Args::new([blocked_dir.clone()]),
                                )
                                .await?,
                            )
                            .await?
                            {
                                dir_msg.clone()
                            } else {
                                file_msg.clone()
                            },
                            &world.look_up("agent.file_safety:_DID_SUFFIX").await?,
                        )
                        .await?;
                        break;
                    }
                }
                if world.is_true(&reason).await? {
                    break;
                }
            }
            if reason.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "agent.file_safety:is_project_env_basename",
                            Args::new([world.get(&resolved, "name").await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                reason = op(world, Op::Add, &text("is a secret-bearing environment file and cannot be read to prevent credential leakage. If you need to check the file structure, read .env.example instead."), &world.look_up("agent.file_safety:_DID_SUFFIX").await?).await?;
            }
        }
        Ok(if world.is_true(&reason).await? {
            {
                let mut shown_22 = String::new();
                shown_22.push_str("Access denied: ");
                shown_22 += &shown(world, &path, ' ', "").await?;
                shown_22.push_str(" ");
                shown_22 += &shown(world, &reason, ' ', "").await?;
                Val::from(shown_22)
            }
        } else {
            Val::None
        })
    })
}

/// `agent.file_safety:raise_if_read_blocked`
fn raise_if_read_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut blocked = Val::None;
        let mut done_1 = block(async {
            blocked = call(
                world,
                "agent.file_safety:get_read_block_error",
                Args::new([path.clone()]),
            )
            .await?;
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
        if world.is_true(&blocked).await? {
            return Err(raised(
                world,
                &call(world, "builtins:ValueError", Args::new([blocked.clone()])).await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `agent.file_safety:_resolve_active_profile_name`
fn resolve_active_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .get(
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "agent.file_safety:_hermes_home_path",
                                        Args::default(),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                            "relative_to",
                            Args::new([op(
                                world,
                                Op::Div,
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "agent.file_safety:_hermes_root_path",
                                            Args::default(),
                                        )
                                        .await?,
                                        "resolve",
                                        Args::default(),
                                    )
                                    .await?,
                                &text("profiles"),
                            )
                            .await?]),
                        )
                        .await?,
                    "parts",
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
        Ok(if world.is_true(&parts).await? {
            item(world, &parts, &Val::Int(0)).await?
        } else {
            text("default")
        })
    })
}

/// `agent.file_safety:_mirror_info`
fn mirror_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let mirror_root = locals.take("mirror_root");
        let inner_path = locals.take("inner_path");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("target_path"),
                call(world, "builtins:str", Args::new([target.clone()])).await?,
            );
            new_1.put(
                text("mirror_root"),
                call(world, "builtins:str", Args::new([mirror_root.clone()])).await?,
            );
            new_1.put(text("inner_path"), inner_path.clone());
            new_1.done()
        })
    })
}

/// `agent.file_safety:classify_sandbox_mirror_target`
fn classify_sandbox_mirror_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let target = call(
            world,
            "agent.file_safety:_resolve_target",
            Args::new([path.clone()]),
        )
        .await?;
        let parts = if !target.is_none() {
            world.get(&target, "parts").await?
        } else {
            Val::tuple([])
        };
        let inner_idx = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([parts.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let part = part_6;
                if !((equal(world, &part, &text("sandboxes")).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &i, &Val::Int(5)).await?,
                        &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    && (equal(
                        world,
                        &item(world, &parts, &op(world, Op::Add, &i, &Val::Int(3)).await?).await?,
                        &text("home"),
                    )
                    .await?)
                    && (equal(
                        world,
                        &item(world, &parts, &op(world, Op::Add, &i, &Val::Int(4)).await?).await?,
                        &text(".hermes"),
                    )
                    .await?))
                {
                    continue;
                }
                found_1 = Some(op(world, Op::Add, &i, &Val::Int(4)).await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if inner_idx.is_none() {
            return Ok(Val::None);
        }
        let inner = if ordered(
            world,
            &op(world, Op::Add, &inner_idx, &Val::Int(1)).await?,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "agent.file_safety:Path",
                    Args::default()
                        .all(
                            &item(
                                world,
                                &parts,
                                &slice(
                                    world,
                                    op(world, Op::Add, &inner_idx, &Val::Int(1)).await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?]),
            )
            .await?
        } else {
            text("")
        };
        call(
            world,
            "agent.file_safety:_mirror_info",
            Args::new([
                target.clone(),
                call(
                    world,
                    "agent.file_safety:Path",
                    Args::default()
                        .all(
                            &item(
                                world,
                                &parts,
                                &slice(
                                    world,
                                    Val::None,
                                    op(world, Op::Add, &inner_idx, &Val::Int(1)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
                inner.clone(),
            ]),
        )
        .await
    })
}

/// `agent.file_safety:_mirror_warning`
fn mirror_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let info = locals.take("info");
        let body = locals.take("body");
        let bypass = locals.take("bypass");
        if info.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .look_up("agent.file_safety:_SANDBOX_MIRROR_WARNING")
                    .await?,
                "format",
                Args::default()
                    .all_named(&info, world)
                    .await?
                    .with(
                        "body",
                        world
                            .call(
                                &body,
                                "format",
                                Args::default().with(
                                    "inner_path",
                                    item(world, &info, &text("inner_path")).await?,
                                ),
                            )
                            .await?,
                    )
                    .with("bypass", bypass.clone()),
            )
            .await
    })
}

/// `agent.file_safety:get_sandbox_mirror_warning`
fn get_sandbox_mirror_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(world, "agent.file_safety:_mirror_warning", Args::new([call(world, "agent.file_safety:classify_sandbox_mirror_target", Args::new([path.clone()])).await?, text("a per-task mirror created by a non-local terminal backend (docker/daytona/etc.). Writes here land on a copy that the host Hermes process never reads — the authoritative file is likely {inner_path!r} under the real HERMES_HOME."), text("this guard after explicit user direction, retry the call")])).await
    })
}

/// `agent.file_safety:classify_container_mirror_target`
fn classify_container_mirror_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mirror_prefix = locals.take("mirror_prefix");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "agent.file_safety:_resolve_target",
                    Args::new([path.clone()]),
                )
                .await?,
                if world.is_true(&mirror_prefix).await? {
                    call(
                        world,
                        "agent.file_safety:_resolve_target",
                        Args::new([mirror_prefix.clone()]),
                    )
                    .await?
                } else {
                    Val::None
                },
            ]),
        )
        .await?;
        let target = part_1;
        let mirror = part_2;
        if target.is_none()
            || mirror.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "agent.file_safety:_is_under",
                        Args::new([target.clone(), mirror.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.file_safety:_mirror_info",
            Args::new([
                target.clone(),
                mirror.clone(),
                world
                    .call(
                        &world
                            .call(&target, "relative_to", Args::new([mirror.clone()]))
                            .await?,
                        "as_posix",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `agent.file_safety:get_container_mirror_warning`
fn get_container_mirror_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mirror_prefix = locals.take("mirror_prefix");
        call(world, "agent.file_safety:_mirror_warning", Args::new([call(world, "agent.file_safety:classify_container_mirror_target", Args::new([path.clone(), mirror_prefix.clone()])).await?, text("the container's bind-mounted home — a per-task mirror that the host Hermes process never reads. The authoritative file is {inner_path!r} under the real HERMES_HOME."), text("after explicit user direction, retry")])).await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.file_safety:_constants_path", constants_path),
    code!("agent.file_safety:_hermes_home_path", hermes_home_path),
    code!("agent.file_safety:_hermes_root_path", hermes_root_path),
    code!("agent.file_safety:_profile_homes", profile_homes),
    code!(
        "agent.file_safety:_credential_store_dirs",
        credential_store_dirs
    ),
    code!("agent.file_safety:deny_key", deny_key),
    code!("agent.file_safety:deny_path_under", deny_path_under),
    code!(
        "agent.file_safety:is_pseudo_filesystem_write_path",
        is_pseudo_filesystem_write_path
    ),
    code!("agent.file_safety:_is_under", is_under),
    code!("agent.file_safety:_resolve_target", resolve_target),
    code!("agent.file_safety:_guard_homes", guard_homes),
    code!("agent.file_safety:_homes_and_resolved", homes_and_resolved),
    code!(
        "agent.file_safety:is_nt_namespace_path",
        is_nt_namespace_path
    ),
    code!("agent.file_safety:_this_computer_name", this_computer_name),
    code!(
        "agent.file_safety:_is_loopback_share_host",
        is_loopback_share_host
    ),
    code!(
        "agent.file_safety:local_drive_spelling",
        local_drive_spelling
    ),
    code!(
        "agent.file_safety:get_nt_namespace_error",
        get_nt_namespace_error
    ),
    code!(
        "agent.file_safety:build_write_denied_paths",
        build_write_denied_paths
    ),
    code!("agent.file_safety:is_credential_name", is_credential_name),
    code!(
        "agent.file_safety:credential_locations",
        credential_locations
    ),
    code!("agent.file_safety:is_broad_root", is_broad_root),
    code!(
        "agent.file_safety:hermes_credential_homes",
        hermes_credential_homes
    ),
    code!(
        "agent.file_safety:resolved_home_credential_stores",
        resolved_home_credential_stores
    ),
    code!(
        "agent.file_safety:build_write_denied_prefixes",
        build_write_denied_prefixes
    ),
    code!(
        "agent.file_safety:get_safe_write_roots",
        get_safe_write_roots
    ),
    code!(
        "agent.file_safety:_approval_paths_by_key",
        approval_paths_by_key
    ),
    code!(
        "agent.file_safety:_classify_write_denial",
        classify_write_denial
    ),
    code!(
        "agent.file_safety:_classify_resolved_write_denial",
        classify_resolved_write_denial
    ),
    code!("agent.file_safety:is_write_denied", is_write_denied),
    code!(
        "agent.file_safety:get_write_denied_error",
        get_write_denied_error
    ),
    code!(
        "agent.file_safety:is_write_approval_required",
        is_write_approval_required
    ),
    code!("agent.file_safety:write_approval_key", write_approval_key),
    code!(
        "agent.file_safety:is_blocked_device_path",
        is_blocked_device_path
    ),
    code!(
        "agent.file_safety:is_project_env_basename",
        is_project_env_basename
    ),
    code!(
        "agent.file_safety:get_read_block_error",
        get_read_block_error
    ),
    code!(
        "agent.file_safety:raise_if_read_blocked",
        raise_if_read_blocked
    ),
    code!(
        "agent.file_safety:_resolve_active_profile_name",
        resolve_active_profile_name
    ),
    code!("agent.file_safety:_mirror_info", mirror_info),
    code!(
        "agent.file_safety:classify_sandbox_mirror_target",
        classify_sandbox_mirror_target
    ),
    code!("agent.file_safety:_mirror_warning", mirror_warning),
    code!(
        "agent.file_safety:get_sandbox_mirror_warning",
        get_sandbox_mirror_warning
    ),
    code!(
        "agent.file_safety:classify_container_mirror_target",
        classify_container_mirror_target
    ),
    code!(
        "agent.file_safety:get_container_mirror_warning",
        get_container_mirror_warning
    ),
];
