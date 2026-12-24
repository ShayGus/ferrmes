//! `hermes_cli.main_container` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.main_container:_unusable_field`
fn unusable_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_info = locals.take("container_info");
        if !contains(
            world,
            &world.look_up("hermes_cli.main_container:_RUNTIMES").await?,
            &item(world, &container_info, &text("backend")).await?,
        )
        .await?
        {
            return Ok(text("backend"));
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.main_container:_FIELD_SHAPES")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let shape = part_6;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &shape,
                                "fullmatch",
                                Args::new([item(world, &container_info, &key).await?]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_1 = Some(key.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.main_container:_probe_container`
fn probe_container(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        let backend = locals.take("backend");
        let env = locals.take("env");
        let via_sudo = locals.take("via_sudo");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "subprocess:run",
                    Args::new([cmd.clone()])
                        .with("capture_output", Val::Bool(true))
                        .with("text", Val::Bool(true))
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace"))
                        .with("timeout", Val::Int(15))
                        .with("check", Val::Bool(false))
                        .with("env", env.clone()),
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
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_1 = block(async {
                    let label = if world.is_true(&via_sudo).await? {
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("sudo ");
                            shown_3 += &shown(world, &backend, ' ', "").await?;
                            Val::from(shown_3)
                        }
                    } else {
                        backend.clone()
                    };
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("Error: timed out waiting for ");
                            shown_4 += &shown(world, &label, ' ', "").await?;
                            shown_4.push_str(" to respond.\nThe ");
                            shown_4 += &shown(world, &backend, ' ', "").await?;
                            shown_4.push_str(" daemon may be unresponsive or starting up.");
                            Val::from(shown_4)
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
        Ok(Val::None)
    })
}

/// `hermes_cli.main_container:routing_off_at_launch`
fn routing_off_at_launch(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let launch_env = call(
            world,
            "hermes_cli.main_container:environ_before_dotenv_all",
            Args::default(),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(&launch_env, "get", Args::new([text("HERMES_DEV")]))
                        .await?,
                    &text("1"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.main_container:is_container_in",
                    Args::new([launch_env.clone()]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.main_container:_fields`
fn fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let info = NewDict::default().done();
        let mut key = Val::None;
        let mut _unused = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut line = thing_2;
            line = world.call(&line, "strip", Args::default()).await?;
            if (contains(world, &line, &text("=")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("#")]))
                            .await?,
                    )
                    .await?)
            {
                let [part_3, part_4, part_5] = unpack(
                    world,
                    &world
                        .call(&line, "partition", Args::new([text("=")]))
                        .await?,
                )
                .await?;
                key = part_3;
                _unused = part_4;
                value = part_5;
                let new_6 = world.call(&value, "strip", Args::default()).await?;
                put_item(
                    world,
                    &info,
                    &world.call(&key, "strip", Args::default()).await?,
                    new_6,
                )
                .await?;
            }
        }
        Ok(info.clone())
    })
}

/// `hermes_cli.main_container:parse_container_mode`
fn parse_container_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let info = call(
            world,
            "hermes_cli.main_container:_fields",
            Args::new([lines.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("backend"),
                world
                    .call(&info, "get", Args::new([text("backend"), text("docker")]))
                    .await?,
            );
            new_1.put(
                text("container_name"),
                world
                    .call(
                        &info,
                        "get",
                        Args::new([text("container_name"), text("hermes-agent")]),
                    )
                    .await?,
            );
            new_1.put(
                text("exec_user"),
                world
                    .call(&info, "get", Args::new([text("exec_user"), text("hermes")]))
                    .await?,
            );
            new_1.put(
                text("hermes_bin"),
                world
                    .call(
                        &info,
                        "get",
                        Args::new([text("hermes_bin"), text("/data/current-package/bin/hermes")]),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.main_container:_names`
fn names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let scope = locals.take("scope");
        if equal(
            world,
            &call(world, "posixpath:normpath", Args::new([root.clone()])).await?,
            &scope,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "posixpath:normpath",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([
                                world.get(&root, "parent").await?,
                                call(world, "os:readlink", Args::new([root.clone()])).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                    &scope,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.main_container:_module_profile`
fn module_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let module_home = locals.take("module_home");
        let scope = call(
            world,
            "posixpath:normpath",
            Args::new([module_home.clone()]),
        )
        .await?;
        home = call(
            world,
            "hermes_cli.main_container:Path",
            Args::new([call(world, "posixpath:abspath", Args::new([home.clone()])).await?]),
        )
        .await?;
        if equal(
            world,
            &call(world, "os:fspath", Args::new([home.clone()])).await?,
            &scope,
        )
        .await?
        {
            return Ok(text(""));
        }
        let roots = if equal(
            world,
            &world.get(&home, "parent.name").await?,
            &text("profiles"),
        )
        .await?
        {
            list(vec![Val::tuple([
                world.get(&home, "parent.parent").await?,
                world.get(&home, "name").await?,
            ])])
        } else {
            list(vec![])
        };
        world
            .call(
                &roots,
                "append",
                Args::new([Val::tuple([home.clone(), text("")])]),
            )
            .await?;
        let mut each_1 = Each::of(world, &roots).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let root = part_3;
            let profile = part_4;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.main_container:_names",
                        Args::new([root.clone(), scope.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(profile.clone());
            }
        }
        let real_scope = call(
            world,
            "hermes_cli.main_container:_real_entry",
            Args::new([scope.clone()]),
        )
        .await?;
        Ok({
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &roots).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let root_2 = part_9;
                let profile_2 = part_10;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.main_container:_reaches",
                            Args::new([
                                call(world, "os:fspath", Args::new([root_2.clone()])).await?,
                                real_scope.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_5 = Some(profile_2.clone());
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.main_container:_real_entry`
fn real_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:join",
            Args::new([
                call(
                    world,
                    "posixpath:realpath",
                    Args::new([call(world, "posixpath:dirname", Args::new([path.clone()])).await?]),
                )
                .await?,
                call(world, "posixpath:basename", Args::new([path.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.main_container:_reaches`
fn reaches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let real_scope = locals.take("real_scope");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(41)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if equal(
                world,
                &call(
                    world,
                    "hermes_cli.main_container:_real_entry",
                    Args::new([path.clone()]),
                )
                .await?,
                &real_scope,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
            let mut done_3 = block(async {
                path = call(
                    world,
                    "posixpath:join",
                    Args::new([
                        call(world, "posixpath:dirname", Args::new([path.clone()])).await?,
                        call(world, "os:readlink", Args::new([path.clone()])).await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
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
            while (contains(
                world,
                &Val::tuple([text(""), text(".")]),
                &call(world, "posixpath:basename", Args::new([path.clone()])).await?,
            )
            .await?)
                && (!equal(
                    world,
                    &call(world, "posixpath:dirname", Args::new([path.clone()])).await?,
                    &path,
                )
                .await?)
            {
                path = call(world, "posixpath:dirname", Args::new([path.clone()])).await?;
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.main_container:_launch_home`
fn launch_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let launch_env = call(
            world,
            "hermes_cli.main_container:environ_before_dotenv_all",
            Args::default(),
        )
        .await?;
        let home = {
            let first_1 = world
                .call(&launch_env, "get", Args::new([text("HOME")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "hermes_cli.main_container:_account_home",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?
            }
        };
        let raw = world
            .call(
                &world
                    .call(
                        &launch_env,
                        "get",
                        Args::new([text("HERMES_HOME"), text("")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&raw).await? {
            call(
                world,
                "hermes_cli.main_container:_expand_in",
                Args::new([raw.clone(), launch_env.clone(), home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.main_container:hermes_root_for_environment",
                Args::new([{
                    let new_2 = NewDict::default();
                    new_2.all(&launch_env, world).await?;
                    new_2.put(text("HOME"), home.clone());
                    new_2.done()
                }]),
            )
            .await?
        })
    })
}

/// `hermes_cli.main_container:_expand_in`
fn expand_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let environ = locals.shared("environ");
        let home = locals.take("home");
        let expanded = call(
            world,
            "re:sub",
            Args::new([
                text("\\$(\\w+|\\{[^}]*\\})"),
                world.closure(
                    "hermes_cli.main_container:_expand_in.<locals>.<lambda>",
                    &[],
                    expand_in_lambda,
                    vec![Param {
                        name: "m",
                        kind: "",
                        default: None,
                    }],
                    &[("environ", &environ)],
                ),
                raw.clone(),
            ])
            .with("flags", world.look_up("re:ASCII").await?),
        )
        .await?;
        if (equal(world, &expanded, &text("~")).await?)
            || world
                .is_true(
                    &world
                        .call(&expanded, "startswith", Args::new([text("~/")]))
                        .await?,
                )
                .await?
        {
            return call(
                world,
                "hermes_cli.main_container:Path",
                Args::new([op(
                    world,
                    Op::Add,
                    &home,
                    &item(
                        world,
                        &expanded,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.main_container:Path",
            Args::new([call(world, "posixpath:expanduser", Args::new([expanded.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_cli.main_container:_expand_in.<locals>.<lambda>`
fn expand_in_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let environ = locals.shared("environ");
        Ok(world
            .call(
                &environ.get(),
                "get",
                Args::new([
                    world
                        .call(
                            &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                            "strip",
                            Args::new([text("{}")]),
                        )
                        .await?,
                    world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                ]),
            )
            .await?)
    })
}

/// `hermes_cli.main_container:read_root_copy`
fn read_root_copy(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let path = world
            .get(
                &world
                    .look_up("hermes_cli.main_container:_startup_fast")
                    .await?,
                "ROOT_CONTAINER_MODE",
            )
            .await?;
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return Ok(Val::None);
        }
        let mut fd = Val::None;
        let mut done_1 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_RDONLY").await?,
                                &world.look_up("os:O_NOFOLLOW").await?,
                            )
                            .await?,
                            &world.look_up("os:O_NONBLOCK").await?,
                        )
                        .await?,
                        &world.look_up("os:O_CLOEXEC").await?,
                    )
                    .await?,
                ]),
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
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.main_container:_refuse_root_copy",
                        Args::new([path.clone(), {
                            let mut shown_3 = String::new();
                            shown_3.push_str("cannot be opened without following links (");
                            shown_3 +=
                                &shown(world, &world.get(&exc, "strerror").await?, ' ', "").await?;
                            shown_3.push_str(")");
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
        let st = call(world, "os:fstat", Args::new([fd.clone()])).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "stat:S_ISREG",
                    Args::new([world.get(&st, "st_mode").await?]),
                )
                .await?,
            )
            .await?)
            || (!equal(world, &world.get(&st, "st_uid").await?, &Val::Int(0)).await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &world.get(&st, "st_mode").await?,
                        &Val::Int(18),
                    )
                    .await?,
                )
                .await?
        {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            call(
                world,
                "hermes_cli.main_container:_refuse_root_copy",
                Args::new([path.clone(), {
                    let mut shown_4 = String::new();
                    shown_4.push_str(
                        "is not a regular file owned by root that only root can write (uid ",
                    );
                    shown_4 += &shown(world, &world.get(&st, "st_uid").await?, ' ', "").await?;
                    shown_4.push_str(", mode ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "stat:filemode",
                            Args::new([world.get(&st, "st_mode").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(")");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        let mut lines = Val::None;
        let scope_5 = call(
            world,
            "os:fdopen",
            Args::new([fd.clone()]).with("encoding", text("utf-8-sig")),
        )
        .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let f = entered_7;
            lines = world
                .call(
                    &world.call(&f, "read", Args::default()).await?,
                    "splitlines",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let module_home = world
            .call(
                &call(
                    world,
                    "hermes_cli.main_container:_fields",
                    Args::new([lines.clone()]),
                )
                .await?,
                "get",
                Args::new([text("hermes_home"), text("")]),
            )
            .await?;
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([module_home.clone()])).await?)
            .await?)
        {
            call(
                world,
                "hermes_cli.main_container:_refuse_root_copy",
                Args::new([path.clone(), {
                    let mut shown_8 = String::new();
                    shown_8.push_str("has no absolute hermes_home= line (found ");
                    shown_8 += &shown(world, &module_home, 'r', "").await?;
                    shown_8.push_str(")");
                    Val::from(shown_8)
                }]),
            )
            .await?;
        }
        let mut module_profile = call(
            world,
            "hermes_cli.main_container:_module_profile",
            Args::new([
                world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                module_home.clone(),
            ]),
        )
        .await?;
        if module_profile.is_none() {
            let launch_home = call(
                world,
                "hermes_cli.main_container:_launch_home",
                Args::default(),
            )
            .await?;
            module_profile = if launch_home.is_none() {
                Val::None
            } else {
                call(
                    world,
                    "hermes_cli.main_container:_module_profile",
                    Args::new([launch_home.clone(), module_home.clone()]),
                )
                .await?
            };
            if module_profile.is_none() {
                return Ok(Val::None);
            }
        }
        Ok({
            let new_9 = NewDict::default();
            new_9
                .all(
                    &call(
                        world,
                        "hermes_cli.main_container:parse_container_mode",
                        Args::new([lines.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_9.put(text("source"), path.clone());
            new_9.put(text("module_profile"), module_profile.clone());
            new_9.done()
        })
    })
}

/// `hermes_cli.main_container:_refuse_root_copy`
fn refuse_root_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let why = locals.take("why");
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Error: ");
                shown_1 += &shown(world, &path, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(world, &why, ' ', "").await?;
                shown_1.push_str(
                    ".\nRe-run the NixOS activation (nixos-rebuild switch) to rewrite it.",
                );
                Val::from(shown_1)
            }])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.main_container:container_exec_info`
fn container_exec_info(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_container_exec_info = world
            .look_up("hermes_cli.config:get_container_exec_info")
            .await?;
        let run_elsewhere_refusal = world
            .look_up("hermes_cli.profiles_run_elsewhere:run_elsewhere_refusal")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let mut root_copy = Val::None;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.main_container:routing_off_at_launch",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            && (!{
                root_copy = call(
                    world,
                    "hermes_cli.main_container:read_root_copy",
                    Args::default(),
                )
                .await?;
                root_copy.clone()
            }
            .is_none())
        {
            return Ok(root_copy.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "posixpath:lexists",
                    Args::new([op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        &text(".container-mode"),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
            && (!world
                .call(&run_elsewhere_refusal, "__call__", Args::default())
                .await?
                .is_none())
        {
            return Ok(Val::None);
        }
        let info = world
            .call(&get_container_exec_info, "__call__", Args::default())
            .await?;
        Ok(
            if world.is_true(&info).await?
                && (!world
                    .call(&run_elsewhere_refusal, "__call__", Args::default())
                    .await?
                    .is_none())
            {
                Val::None
            } else {
                info.clone()
            },
        )
    })
}

/// `hermes_cli.main_container:exec_in_container`
fn exec_in_container(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_info = locals.take("container_info");
        let cli_args = locals.take("cli_args");
        let explicit_profile = locals.take("explicit_profile");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let unusable = call(
            world,
            "hermes_cli.main_container:_unusable_field",
            Args::new([container_info.clone()]),
        )
        .await?;
        if world.is_true(&unusable).await? {
            let source = {
                let first_1 = world
                    .call(&container_info, "get", Args::new([text("source")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        &text(".container-mode"),
                    )
                    .await?
                }
            };
            call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Error: ");
shown_2 += &shown(world, &source, ' ', "").await?;
shown_2.push_str(" has ");
shown_2 += &shown(world, &unusable, ' ', "").await?;
shown_2.push_str("=");
shown_2 += &shown(world, &item(world, &container_info, &unusable).await?, 'r', "").await?;
shown_2.push_str(", which container routing does not accept (backend is one of ");
shown_2 += &shown(world, &world.call(&text(", "), "join", Args::new([call(world, "builtins:sorted", Args::new([world.look_up("hermes_cli.main_container:_RUNTIMES").await?])).await?])).await?, ' ', "").await?;
shown_2.push_str("; container_name and exec_user are plain names; hermes_bin is an absolute path).\nRe-run the NixOS activation (nixos-rebuild switch) to rewrite the file.");
Val::from(shown_2) }]).with("file", world.look_up("sys:stderr").await?)).await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let module_profile = world
            .call(&container_info, "get", Args::new([text("module_profile")]))
            .await?;
        if world.is_true(&module_profile).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.main_container:PROFILE_ID_RE")
                                .await?,
                            "fullmatch",
                            Args::new([module_profile.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("Error: cannot route invalid profile name ");
                    shown_3 += &shown(world, &module_profile, 'r', "").await?;
                    shown_3.push_str(" into the container.");
                    Val::from(shown_3)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let backend = item(world, &container_info, &text("backend")).await?;
        let container_name = item(world, &container_info, &text("container_name")).await?;
        let exec_user = item(world, &container_info, &text("exec_user")).await?;
        let hermes_bin = item(world, &container_info, &text("hermes_bin")).await?;
        let launch_env = call(
            world,
            "hermes_cli.main_container:environ_before_dotenv_all",
            Args::default(),
        )
        .await?;
        let launch_path = world
            .call(
                &launch_env,
                "get",
                Args::new([text("PATH"), world.look_up("os:defpath").await?]),
            )
            .await?;
        let runtime = call(
            world,
            "shutil:which",
            Args::new([backend.clone()]).with("path", launch_path.clone()),
        )
        .await?;
        if !world.is_true(&runtime).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Error: ");
                    shown_4 += &shown(world, &backend, ' ', "").await?;
                    shown_4.push_str(" not found on PATH. Cannot route to container.");
                    Val::from(shown_4)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        }
        let inspect_cmd = list(vec![
            runtime.clone(),
            text("inspect"),
            text("--format"),
            text("ok"),
            container_name.clone(),
        ]);
        let mut cmd_prefix = list(vec![runtime.clone()]);
        if !equal(
            world,
            &world
                .get(
                    &call(
                        world,
                        "hermes_cli.main_container:_probe_container",
                        Args::new([inspect_cmd.clone(), backend.clone(), launch_env.clone()]),
                    )
                    .await?,
                    "returncode",
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            let sudo_path = call(
                world,
                "shutil:which",
                Args::new([text("sudo")]).with("path", launch_path.clone()),
            )
            .await?;
            if !world.is_true(&sudo_path).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Error: container '");
                        shown_5 += &shown(world, &container_name, ' ', "").await?;
                        shown_5.push_str("' not found via ");
                        shown_5 += &shown(world, &backend, ' ', "").await?;
                        shown_5.push_str(
                            ".\nThe container may be running under root. Try: sudo hermes ",
                        );
                        shown_5 += &shown(
                            world,
                            &world
                                .call(&text(" "), "join", Args::new([cli_args.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
                call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
            }
            cmd_prefix = list(vec![sudo_path.clone(), text("-n"), runtime.clone()]);
            if !equal(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "hermes_cli.main_container:_probe_container",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &item(
                                        world,
                                        &cmd_prefix,
                                        &slice(world, Val::None, Val::Int(2), Val::None).await?,
                                    )
                                    .await?,
                                    &inspect_cmd,
                                )
                                .await?,
                                backend.clone(),
                                launch_env.clone(),
                            ])
                            .with("via_sudo", Val::Bool(true)),
                        )
                        .await?,
                        "returncode",
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?
            {
                call(world, "builtins:print", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("Error: container '");
shown_6 += &shown(world, &container_name, ' ', "").await?;
shown_6.push_str("' not found via ");
shown_6 += &shown(world, &backend, ' ', "").await?;
shown_6.push_str(".\n\nThe container is likely running as root. Your user cannot see it\nbecause ");
shown_6 += &shown(world, &backend, ' ', "").await?;
shown_6.push_str(" uses per-user namespaces. Grant passwordless\nsudo for ");
shown_6 += &shown(world, &backend, ' ', "").await?;
shown_6.push_str(" — the -n (non-interactive) flag is required\nbecause a password prompt would hang or break piped commands.\n\nOn NixOS:\n\n  security.sudo.extraRules = [{\n    users = [ \"");
shown_6 += &shown(world, &call(world, "os:getenv", Args::new([text("USER"), text("your-user")])).await?, ' ', "").await?;
shown_6.push_str("\" ];\n    commands = [{ command = \"");
shown_6 += &shown(world, &runtime, ' ', "").await?;
shown_6.push_str("\"; options = [ \"NOPASSWD\" ]; }];\n  }];\n\nOr run: sudo hermes ");
shown_6 += &shown(world, &world.call(&text(" "), "join", Args::new([cli_args.clone()])).await?, ' ', "").await?;
Val::from(shown_6) }]).with("file", world.look_up("sys:stderr").await?)).await?;
                call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
            }
        }
        let env_flags = list(vec![]);
        let mut each_7 = Each::of(
            world,
            &Val::tuple([
                text("TERM"),
                text("COLORTERM"),
                text("LANG"),
                text("LC_ALL"),
            ]),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let var = thing_8;
            let val = world
                .call(&launch_env, "get", Args::new([var.clone()]))
                .await?;
            if world.is_true(&val).await? {
                world
                    .call(
                        &env_flags,
                        "extend",
                        Args::new([list(vec![text("-e"), {
                            let mut shown_9 = String::new();
                            shown_9 += &shown(world, &var, ' ', "").await?;
                            shown_9.push_str("=");
                            shown_9 += &shown(world, &val, ' ', "").await?;
                            Val::from(shown_9)
                        }])]),
                    )
                    .await?;
            }
        }
        if world.is_true(&module_profile).await? && explicit_profile.is_none() {
            world
                .call(
                    &env_flags,
                    "extend",
                    Args::new([list(vec![text("-e"), {
                        let mut shown_10 = String::new();
                        shown_10.push_str("HERMES_HOME=/data/.hermes/profiles/");
                        shown_10 += &shown(world, &module_profile, ' ', "").await?;
                        Val::from(shown_10)
                    }])]),
                )
                .await?;
        }
        let profile_args = if !module_profile.is_none() && world.is_true(&explicit_profile).await? {
            list(vec![text("--profile"), explicit_profile.clone()])
        } else {
            list(vec![])
        };
        let exec_cmd = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &cmd_prefix,
                            &list(vec![
                                text("exec"),
                                if world
                                    .is_true(
                                        &call(world, "sys:stdin.isatty", Args::default()).await?,
                                    )
                                    .await?
                                {
                                    text("-it")
                                } else {
                                    text("-i")
                                },
                                text("-u"),
                                exec_user.clone(),
                            ]),
                        )
                        .await?,
                        &env_flags,
                    )
                    .await?,
                    &list(vec![container_name.clone(), hermes_bin.clone()]),
                )
                .await?,
                &profile_args,
            )
            .await?,
            &cli_args,
        )
        .await?;
        call(
            world,
            "os:execve",
            Args::new([
                item(world, &exec_cmd, &Val::Int(0)).await?,
                exec_cmd.clone(),
                launch_env.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.main_container:_unusable_field", unusable_field),
    code!(
        "hermes_cli.main_container:_probe_container",
        probe_container
    ),
    code!(
        "hermes_cli.main_container:routing_off_at_launch",
        routing_off_at_launch
    ),
    code!("hermes_cli.main_container:_fields", fields),
    code!(
        "hermes_cli.main_container:parse_container_mode",
        parse_container_mode
    ),
    code!("hermes_cli.main_container:_names", names),
    code!("hermes_cli.main_container:_module_profile", module_profile),
    code!("hermes_cli.main_container:_real_entry", real_entry),
    code!("hermes_cli.main_container:_reaches", reaches),
    code!("hermes_cli.main_container:_launch_home", launch_home),
    code!("hermes_cli.main_container:_expand_in", expand_in),
    code!("hermes_cli.main_container:read_root_copy", read_root_copy),
    code!(
        "hermes_cli.main_container:_refuse_root_copy",
        refuse_root_copy
    ),
    code!(
        "hermes_cli.main_container:container_exec_info",
        container_exec_info
    ),
    code!(
        "hermes_cli.main_container:exec_in_container",
        exec_in_container
    ),
];
