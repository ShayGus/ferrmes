//! `hermes_cli._startup_fast` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli._startup_fast:_read_text`
fn read_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone()]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                return Ok(Flow::Return(
                    world.call(&handle, "read", Args::default()).await?,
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeDecodeError")?,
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

/// `hermes_cli._startup_fast:normalize_hermes_home_env`
fn normalize_hermes_home_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_HOME"), text("")]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&raw, "strip", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let expanded = call(
            world,
            "posixpath:expanduser",
            Args::new([call(
                world,
                "posixpath:expandvars",
                Args::new([world.call(&raw, "strip", Args::default()).await?]),
            )
            .await?]),
        )
        .await?;
        if !equal(world, &expanded, &raw).await? {
            let new_1 = expanded.clone();
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("HERMES_HOME"),
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:_realpath_or_self`
fn realpath_or_self(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "posixpath:realpath", Args::new([path.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(path.clone()));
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

/// `hermes_cli._startup_fast:ensure_project_root_on_path`
fn ensure_project_root_on_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = call(
            world,
            "hermes_cli._startup_fast:project_root_str",
            Args::default(),
        )
        .await?;
        let normalized_root = call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "hermes_cli._startup_fast:_realpath_or_self",
                Args::new([project_root.clone()]),
            )
            .await?]),
        )
        .await?;
        let new_4 = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.look_up("sys:path").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !(!world.is_true(&entry).await?
                    || (!equal(
                        world,
                        &call(
                            world,
                            "posixpath:normcase",
                            Args::new([call(
                                world,
                                "hermes_cli._startup_fast:_realpath_or_self",
                                Args::new([entry.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        &normalized_root,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(entry.clone());
            }
            all_1
        });
        put_item(
            world,
            &world.look_up("sys:path").await?,
            &slice(world, Val::None, Val::None, Val::None).await?,
            new_4,
        )
        .await?;
        call(
            world,
            "sys:path.insert",
            Args::new([Val::Int(0), project_root.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:is_global_fast_version_argv`
fn is_global_fast_version_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([list(vec![text("--version")]), list(vec![text("-V")])]),
                &argv,
            )
            .await?,
        ))
    })
}

/// `hermes_cli._startup_fast:is_desktop_ssh_backend_argv`
fn is_desktop_ssh_backend_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        Ok(Val::Bool(
            contains(world, &argv, &text("--ssh-session-token-file")).await?,
        ))
    })
}

/// `hermes_cli._startup_fast:is_container_startup_environment`
fn is_container_startup_environment(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "posixpath:exists", Args::new([text("/.dockerenv")])).await?)
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([text("/run/.containerenv")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let cgroup = {
            let first_1 = call(
                world,
                "hermes_cli._startup_fast:_read_text",
                Args::new([text("/proc/1/cgroup")]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        Ok(Val::Bool(
            (contains(world, &cgroup, &text("docker")).await?)
                || (contains(world, &cgroup, &text("podman")).await?)
                || (contains(world, &cgroup, &text("/lxc/")).await?),
        ))
    })
}

/// `hermes_cli._startup_fast:active_profile_may_override_home`
fn active_profile_may_override_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_root = locals.take("hermes_root");
        let active = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "hermes_cli._startup_fast:_read_text",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([hermes_root.clone(), text("active_profile")]),
                        )
                        .await?]),
                    )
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
            .await?;
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_2 = active.clone();
                if world.is_true(&first_2).await? {
                    Val::Bool(!equal(world, &active, &text("default")).await?)
                } else {
                    first_2
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli._startup_fast:_default_home`
fn default_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "posixpath:join",
            Args::new([
                call(world, "posixpath:expanduser", Args::new([text("~")])).await?,
                text(".hermes"),
            ]),
        )
        .await
    })
}

/// `hermes_cli._startup_fast:_resolved_home`
fn resolved_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_HOME"), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli._startup_fast:_default_home",
                    Args::default(),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli._startup_fast:container_mode_may_be_active`
fn container_mode_may_be_active(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if (equal(
            world,
            &call(world, "os:environ.get", Args::new([text("HERMES_DEV")])).await?,
            &text("1"),
        )
        .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli._startup_fast:is_container_startup_environment",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "posixpath:lexists",
                    Args::new([world
                        .look_up("hermes_cli._startup_fast:ROOT_CONTAINER_MODE")
                        .await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let hermes_home = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_HOME"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&hermes_home).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([hermes_home.clone(), text(".container-mode")]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
            let parent_name = call(
                world,
                "posixpath:basename",
                Args::new([call(
                    world,
                    "posixpath:dirname",
                    Args::new([call(
                        world,
                        "posixpath:normpath",
                        Args::new([hermes_home.clone()]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            return Ok({
                let first_1 = Val::Bool(!equal(world, &parent_name, &text("profiles")).await?);
                if world.is_true(&first_1).await? {
                    call(
                        world,
                        "hermes_cli._startup_fast:active_profile_may_override_home",
                        Args::new([hermes_home.clone()]),
                    )
                    .await?
                } else {
                    first_1
                }
            });
        }
        let default_home = call(
            world,
            "hermes_cli._startup_fast:_default_home",
            Args::default(),
        )
        .await?;
        Ok({
            let first_2 = call(
                world,
                "hermes_cli._startup_fast:active_profile_may_override_home",
                Args::new([default_home.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "posixpath:exists",
                    Args::new([call(
                        world,
                        "posixpath:join",
                        Args::new([default_home.clone(), text(".container-mode")]),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli._startup_fast:_parse_openai_version_text`
fn parse_openai_version_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut each_1 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let stripped = world.call(&line, "strip", Args::default()).await?;
            if !(world
                .is_true(
                    &world
                        .call(&stripped, "startswith", Args::new([text("__version__")]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&stripped, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let _key = part_3;
            let _sep = part_4;
            let mut value = part_5;
            value = world
                .call(
                    &world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&value, "split", Args::new([text("#"), Val::Int(1)]))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "strip",
                    Args::new([text("\"'")]),
                )
                .await?;
            return Ok({
                let first_6 = value.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::None
                }
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:_read_openai_version_source`
fn read_openai_version_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let version_file = call(
            world,
            "posixpath:join",
            Args::new([root.clone(), text("openai"), text("_version.py")]),
        )
        .await?;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([version_file.clone()]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                return Ok(Flow::Return(
                    world.call(&handle, "read", Args::default()).await?,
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeDecodeError")?,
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
        if !world.is_true(&root).await?
            || world
                .is_true(&call(world, "posixpath:isdir", Args::new([root.clone()])).await?)
                .await?
        {
            return Ok(Val::None);
        }
        let mut done_6 = block(async {
            let importer = call(world, "zipimport:zipimporter", Args::new([root.clone()])).await?;
            let member = if world
                .is_true(&world.get(&importer, "prefix").await?)
                .await?
            {
                call(
                    world,
                    "posixpath:join",
                    Args::new([
                        world.get(&importer, "prefix").await?,
                        text("openai"),
                        text("_version.py"),
                    ]),
                )
                .await?
            } else {
                call(
                    world,
                    "posixpath:join",
                    Args::new([text("openai"), text("_version.py")]),
                )
                .await?
            };
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&importer, "get_data", Args::new([member.clone()]))
                            .await?,
                        "decode",
                        Args::new([text("utf-8-sig")]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("zipimport:ZipImportError").await?,
                    world.name("builtins:UnicodeDecodeError")?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:read_openai_version`
fn read_openai_version(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(world, &world.look_up("sys:path").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let base = thing_2;
            let text_ = call(
                world,
                "hermes_cli._startup_fast:_read_openai_version_source",
                Args::new([{
                    let first_3 = base.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(world, "os:getcwd", Args::default()).await?
                    }
                }]),
            )
            .await?;
            if text_.is_none() {
                continue;
            }
            let version = call(
                world,
                "hermes_cli._startup_fast:_parse_openai_version_text",
                Args::new([text_.clone()]),
            )
            .await?;
            if !version.is_none() {
                return Ok(version.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:read_install_method`
fn read_install_method(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = call(
            world,
            "hermes_cli._startup_fast:_read_text",
            Args::new([call(
                world,
                "posixpath:join",
                Args::new([
                    call(
                        world,
                        "hermes_cli._startup_fast:_resolved_home",
                        Args::default(),
                    )
                    .await?,
                    text(".install_method"),
                ]),
            )
            .await?]),
        )
        .await?;
        Ok({
            let first_1 = world
                .call(
                    &world
                        .call(
                            &{
                                let first_2 = method.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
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
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli._startup_fast:print_fast_version_info`
fn print_fast_version_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let check_updates = locals.take("check_updates");
        let mut done_1 = block(async {
            let format_banner_version_label = world
                .look_up("hermes_cli.banner:format_banner_version_label")
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([world
                    .call(&format_banner_version_label, "__call__", Args::default())
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let release_date = world.look_up("hermes_cli:__release_date__").await?;
                    let get_version_info = world
                        .look_up("hermes_cli.version_info:get_version_info")
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("Hermes Agent v");
                            shown_3 += &shown(
                                world,
                                &world
                                    .get(
                                        &world
                                            .call(&get_version_info, "__call__", Args::default())
                                            .await?,
                                        "derived_version",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str(" (");
                            shown_3 += &shown(world, &release_date, ' ', "").await?;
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
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Install directory: ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli._startup_fast:project_root_str",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        let mut install_method = Val::None;
        let mut done_5 = block(async {
            let path = world.look_up("pathlib:Path").await?;
            let detect_install_method = world
                .look_up("hermes_cli.config:detect_install_method")
                .await?;
            install_method = world
                .call(
                    &detect_install_method,
                    "__call__",
                    Args::new([world
                        .call(
                            &path,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli._startup_fast:project_root_str",
                                Args::default(),
                            )
                            .await?]),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    install_method = call(
                        world,
                        "hermes_cli._startup_fast:read_install_method",
                        Args::default(),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&install_method).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("Install method: ");
                    shown_7 += &shown(world, &install_method, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_8 = String::new();
                shown_8.push_str("Python: ");
                shown_8 += &shown(
                    world,
                    &item(
                        world,
                        &call(world, "sys:version.split", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            }]),
        )
        .await?;
        let openai_version = call(
            world,
            "hermes_cli._startup_fast:read_openai_version",
            Args::default(),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([if world.is_true(&openai_version).await? {
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str("OpenAI SDK: ");
                    shown_9 += &shown(world, &openai_version, ' ', "").await?;
                    Val::from(shown_9)
                }
            } else {
                text("OpenAI SDK: Not installed")
            }]),
        )
        .await?;
        if !world.is_true(&check_updates).await? {
            return Ok(Val::None);
        }
        let configbackendunavailable = world
            .look_up("hermes_cli.config_backend:ConfigBackendUnavailable")
            .await?;
        let mut done_10 = block(async {
            let update_available_no_count = world
                .look_up("hermes_cli.source_check:UPDATE_AVAILABLE_NO_COUNT")
                .await?;
            let check_for_updates = world
                .look_up("hermes_cli.source_check:check_for_updates")
                .await?;
            let recommended_update_command = world
                .look_up("hermes_cli.config:recommended_update_command")
                .await?;
            let status = world
                .call(
                    &check_for_updates,
                    "__call__",
                    Args::default().with("passive", Val::Bool(true)),
                )
                .await?;
            let behind = world
                .call(&status, "get", Args::new([text("behind")]))
                .await?;
            if world
                .is_true(
                    &world
                        .call(&status, "get", Args::new([text("rollback")]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("Newer than stable release v");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(&status, "get", Args::new([text("sourceVersion")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str(" — '");
                        shown_11 += &shown(
                            world,
                            &world
                                .call(&recommended_update_command, "__call__", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str("' moves back to it");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            } else if equal(world, &behind, &update_available_no_count).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("Update available — run '");
                        shown_12 += &shown(
                            world,
                            &world
                                .call(&recommended_update_command, "__call__", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str("'");
                        Val::from(shown_12)
                    }]),
                )
                .await?;
            } else if world.is_true(&behind).await?
                && (ordered(world, &behind, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                let commits_word = if equal(world, &behind, &Val::Int(1)).await? {
                    text("commit")
                } else {
                    text("commits")
                };
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("Update available: ");
                        shown_13 += &shown(world, &behind, ' ', "").await?;
                        shown_13.push_str(" ");
                        shown_13 += &shown(world, &commits_word, ' ', "").await?;
                        shown_13.push_str(" behind — run '");
                        shown_13 += &shown(
                            world,
                            &world
                                .call(&recommended_update_command, "__call__", Args::default())
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_13.push_str("'");
                        Val::from(shown_13)
                    }]),
                )
                .await?;
            } else if equal(world, &behind, &Val::Int(0)).await? {
                call(world, "builtins:print", Args::new([text("Up to date")])).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_10 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &Val::tuple([
                    world.name("builtins:Exception")?,
                    configbackendunavailable.clone(),
                ]),
            )
            .await?
            {
                done_10 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli._startup_fast:try_fast_version`
fn try_fast_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut argv = locals.take("argv");
        if argv.is_none() {
            argv = item(
                world,
                &world.look_up("sys:argv").await?,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli._startup_fast:is_global_fast_version_argv",
                    Args::new([argv.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli._startup_fast:container_mode_may_be_active",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli._startup_fast:print_fast_version_info",
            Args::default(),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli._startup_fast:_read_text", read_text),
    code!(
        "hermes_cli._startup_fast:normalize_hermes_home_env",
        normalize_hermes_home_env
    ),
    code!(
        "hermes_cli._startup_fast:_realpath_or_self",
        realpath_or_self
    ),
    code!(
        "hermes_cli._startup_fast:ensure_project_root_on_path",
        ensure_project_root_on_path
    ),
    code!(
        "hermes_cli._startup_fast:is_global_fast_version_argv",
        is_global_fast_version_argv
    ),
    code!(
        "hermes_cli._startup_fast:is_desktop_ssh_backend_argv",
        is_desktop_ssh_backend_argv
    ),
    code!(
        "hermes_cli._startup_fast:is_container_startup_environment",
        is_container_startup_environment
    ),
    code!(
        "hermes_cli._startup_fast:active_profile_may_override_home",
        active_profile_may_override_home
    ),
    code!("hermes_cli._startup_fast:_default_home", default_home),
    code!("hermes_cli._startup_fast:_resolved_home", resolved_home),
    code!(
        "hermes_cli._startup_fast:container_mode_may_be_active",
        container_mode_may_be_active
    ),
    code!(
        "hermes_cli._startup_fast:_parse_openai_version_text",
        parse_openai_version_text
    ),
    code!(
        "hermes_cli._startup_fast:_read_openai_version_source",
        read_openai_version_source
    ),
    code!(
        "hermes_cli._startup_fast:read_openai_version",
        read_openai_version
    ),
    code!(
        "hermes_cli._startup_fast:read_install_method",
        read_install_method
    ),
    code!(
        "hermes_cli._startup_fast:print_fast_version_info",
        print_fast_version_info
    ),
    code!(
        "hermes_cli._startup_fast:try_fast_version",
        try_fast_version
    ),
];
