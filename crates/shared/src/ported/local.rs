//! `terminal_backends.local` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.local:_default_terminal_temp_dir`
fn default_terminal_temp_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        &text("cache"),
                    )
                    .await?,
                    &text("terminal"),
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

/// `terminal_backends.local:cleanup_terminal_temp_cache`
fn cleanup_terminal_temp_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_age_hours = locals.take("max_age_hours");
        let root = Shared::of(
            call(
                world,
                "terminal_backends.local:_default_terminal_temp_dir",
                Args::default(),
            )
            .await?,
        );
        if root.get().is_none() {
            return Ok(Val::Int(0));
        }
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let cutoff = Shared::of(
            op(
                world,
                Op::Sub,
                &now.get(),
                &op(world, Op::Mul, &max_age_hours, &Val::Int(3600)).await?,
            )
            .await?,
        );
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = call(
                world,
                "builtins:list",
                Args::new([world.call(&root.get(), "iterdir", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mtimes = NewDict::default().done();
        let group_newest = NewDict::default().done();
        let mut f = Val::None;
        let mut mt = Val::None;
        let mut m = Val::None;
        let mut each_3 = Each::of(world, &entries).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            f = thing_4;
            let mut done_5 = block(async {
                let value_6 = world
                    .get(&world.call(&f, "stat", Args::default()).await?, "st_mtime")
                    .await?;
                put_item(world, &mtimes, &f, value_6.clone()).await?;
                mt = value_6.clone();
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_5 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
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
            if world
                .is_true(&{
                    m = world
                        .call(
                            &world
                                .look_up("terminal_backends.local:_BG_GROUP_RE")
                                .await?,
                            "match",
                            Args::new([world.get(&f, "name").await?]),
                        )
                        .await?;
                    m.clone()
                })
                .await?
            {
                let new_8 = call(
                    world,
                    "builtins:max",
                    Args::new([
                        world
                            .call(
                                &group_newest,
                                "get",
                                Args::new([
                                    world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                    Val::Float(0.0),
                                ]),
                            )
                            .await?,
                        mt.clone(),
                    ]),
                )
                .await?;
                put_item(
                    world,
                    &group_newest,
                    &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                    new_8,
                )
                .await?;
            }
        }
        let group_touched = world.closure(
            "terminal_backends.local:cleanup_terminal_temp_cache.<locals>.group_touched",
            &[],
            cleanup_terminal_temp_cache_group_touched,
            vec![Param {
                name: "stem",
                kind: "",
                default: None,
            }],
            &[("cutoff", &cutoff), ("now", &now), ("root", &root)],
        );
        let mut removed = Val::Int(0);
        let mut each_9 = Each::of(world, &mtimes).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            f = thing_10;
            m = world
                .call(
                    &world
                        .look_up("terminal_backends.local:_BG_GROUP_RE")
                        .await?,
                    "match",
                    Args::new([world.get(&f, "name").await?]),
                )
                .await?;
            if world.is_true(&m).await? {
                if world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:written_since",
                            Args::new([
                                item(
                                    world,
                                    &group_newest,
                                    &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                )
                                .await?,
                                cutoff.get(),
                                now.get(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &group_touched,
                                    "__call__",
                                    Args::new([world
                                        .call(&m, "group", Args::new([Val::Int(1)]))
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
            } else if world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:subtree_touched_since",
                        Args::new([f.clone(), cutoff.get()]),
                    )
                    .await?,
                )
                .await?
            {
                continue;
            }
            let mut done_11 = block(async {
                drop(
                    if world
                        .is_true(&world.call(&f, "is_dir", Args::default()).await?)
                        .await?
                    {
                        call(
                            world,
                            "shutil:rmtree",
                            Args::new([f.clone()]).with("ignore_errors", Val::Bool(true)),
                        )
                        .await?
                    } else {
                        world.call(&f, "unlink", Args::default()).await?
                    },
                );
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                    done_11 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut done_13 = block(async {
                call(world, "os:lstat", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_13 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:FileNotFoundError")?).await? {
                    done_13 = block(async {
                        removed = change(world, Op::Add, &removed, &Val::Int(1)).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_14, &world.name("builtins:OSError")?).await? {
                    done_13 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_13? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(removed.clone())
    })
}

/// `terminal_backends.local:cleanup_terminal_temp_cache.<locals>.group_touched`
fn cleanup_terminal_temp_cache_group_touched(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stem = locals.take("stem");
        let cutoff = locals.shared("cutoff");
        let now = locals.shared("now");
        let root = locals.shared("root");
        let mut each_1 =
            Each::of(world, &Val::tuple([text("log"), text("pid"), text("exit")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sfx = thing_2;
            let mut done_3 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:written_since",
                            Args::new([
                                world
                                    .get(
                                        &world
                                            .call(
                                                &op(world, Op::Div, &root.get(), &{
                                                    let mut shown_4 = String::new();
                                                    shown_4 +=
                                                        &shown(world, &stem, ' ', "").await?;
                                                    shown_4.push_str(".");
                                                    shown_4 += &shown(world, &sfx, ' ', "").await?;
                                                    Val::from(shown_4)
                                                })
                                                .await?,
                                                "stat",
                                                Args::default(),
                                            )
                                            .await?,
                                        "st_mtime",
                                    )
                                    .await?,
                                cutoff.get(),
                                now.get(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(true)));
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
        }
        Ok(Val::Bool(false))
    })
}

/// `terminal_backends.local:_prune_terminal_temp_once`
fn prune_terminal_temp_once(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("terminal_backends.local:_terminal_temp_prune_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(
                    &world
                        .look_up("terminal_backends.local:_terminal_temp_pruned_once")
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            put_global(
                world,
                "terminal_backends.local",
                "_terminal_temp_pruned_once",
                Val::Bool(true),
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
        let mut done_3 = block(async {
            call(
                world,
                "terminal_backends.local:cleanup_terminal_temp_cache",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("terminal_backends.local:logger").await?,
                            "debug",
                            Args::new([text("Terminal temp prune failed: %s"), exc.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_msys_to_windows_path`
fn msys_to_windows_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        Ok(
            if world
                .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                .await?
            {
                call(
                    world,
                    "terminal_backends.local:msys_drive_to_windows",
                    Args::new([cwd.clone()]),
                )
                .await?
            } else {
                cwd.clone()
            },
        )
    })
}

/// `terminal_backends.local:msys_drive_to_windows`
fn msys_drive_to_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let m = {
            let first_1 = cwd.clone();
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "re:match",
                    Args::new([
                        text("^/(?:(?:cygdrive|mnt)/)?([a-zA-Z])(/.*)?$"),
                        cwd.clone(),
                    ]),
                )
                .await?
            } else {
                first_1
            }
        };
        if !world.is_true(&m).await? {
            return Ok(cwd.clone());
        }
        let tail = world
            .call(
                &{
                    let first_2 = world.call(&m, "group", Args::new([Val::Int(2)])).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
                "replace",
                Args::new([text("/"), text("\\")]),
            )
            .await?;
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        "upper",
                        Args::default(),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(":");
            shown_3 += &shown(
                world,
                &{
                    let first_4 = tail.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        call(world, "builtins:chr", Args::new([Val::Int(92)])).await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        })
    })
}

/// `terminal_backends.local:_resolve_local_initial_cwd`
fn resolve_local_initial_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let launch = call(
            world,
            "terminal_backends.local:process_cwd",
            Args::default(),
        )
        .await?;
        let current = {
            let first_1 = launch.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "posixpath:expanduser", Args::new([text("~")])).await?
            }
        };
        let mut expanded = if world.is_true(&cwd).await? {
            call(world, "posixpath:expanduser", Args::new([cwd.clone()])).await?
        } else {
            current.clone()
        };
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            expanded = call(
                world,
                "terminal_backends.local:_msys_to_windows_path",
                Args::new([expanded.clone()]),
            )
            .await?;
            if world
                .is_true(&call(world, "ntpath:isabs", Args::new([expanded.clone()])).await?)
                .await?
            {
                return Ok(expanded.clone());
            }
        }
        if world
            .is_true(&call(world, "posixpath:isabs", Args::new([expanded.clone()])).await?)
            .await?
        {
            return Ok(expanded.clone());
        }
        let candidate = if world.is_true(&launch).await? {
            call(world, "posixpath:abspath", Args::new([expanded.clone()])).await?
        } else {
            call(
                world,
                "posixpath:normpath",
                Args::new([call(
                    world,
                    "posixpath:join",
                    Args::new([current.clone(), expanded.clone()]),
                )
                .await?]),
            )
            .await?
        };
        if !(world
            .is_true(&call(world, "posixpath:isdir", Args::new([candidate.clone()])).await?)
            .await?)
        {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .get(
                            &call(
                                world,
                                "terminal_backends.local:Path",
                                Args::new([expanded.clone()]),
                            )
                            .await?,
                            "parts",
                        )
                        .await?,
                    world
                        .get(
                            &call(
                                world,
                                "terminal_backends.local:Path",
                                Args::new([current.clone()]),
                            )
                            .await?,
                            "parts",
                        )
                        .await?,
                ]),
            )
            .await?;
            let wanted = part_2;
            let have = part_3;
            if world.is_true(&wanted).await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([wanted.clone()])).await?,
                    &call(world, "builtins:len", Args::new([have.clone()])).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                && (equal(
                    world,
                    &item(
                        world,
                        &have,
                        &slice(
                            world,
                            negative(
                                world,
                                &call(world, "builtins:len", Args::new([wanted.clone()])).await?,
                            )
                            .await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &wanted,
                )
                .await?)
            {
                return Ok(current.clone());
            }
        }
        Ok(candidate.clone())
    })
}

/// `terminal_backends.local:_windows_to_msys_path`
fn windows_to_msys_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let m = {
            let first_2 = world.look_up("terminal_backends.local:_IS_WINDOWS").await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = cwd.clone();
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "re:match",
                            Args::new([text("^([a-zA-Z]):[\\\\/]*(.*)$"), cwd.clone()]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        if !world.is_true(&m).await? {
            return Ok(cwd.clone());
        }
        let tail = world
            .call(
                &world
                    .call(
                        &{
                            let first_3 = world.call(&m, "group", Args::new([Val::Int(2)])).await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        },
                        "replace",
                        Args::new([text("\\"), text("/")]),
                    )
                    .await?,
                "lstrip",
                Args::new([text("/")]),
            )
            .await?;
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("/");
            shown_4 += &shown(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str("/");
            shown_4 += &shown(world, &tail, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `terminal_backends.local:_bash_safe_path`
fn bash_safe_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(
            if world
                .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                .await?
                && world.is_true(&path).await?
            {
                world
                    .call(
                        &call(
                            world,
                            "terminal_backends.local:_windows_to_msys_path",
                            Args::new([path.clone()]),
                        )
                        .await?,
                        "replace",
                        Args::new([text("\\"), text("/")]),
                    )
                    .await?
            } else {
                path.clone()
            },
        )
    })
}

/// `terminal_backends.local:_quote_bash_path`
fn quote_bash_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let shlex = world.look_up("shlex").await?;
        world
            .call(
                &shlex,
                "quote",
                Args::new([call(
                    world,
                    "terminal_backends.local:_bash_safe_path",
                    Args::new([path.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `terminal_backends.local:_stage_bash_command`
fn stage_bash_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_string = locals.take("cmd_string");
        let temp_dir = locals.take("temp_dir");
        let mut script = Val::None;
        let mut quoted = Val::None;
        let scope_1 = call(
            world,
            "tempfile:NamedTemporaryFile",
            Args::default()
                .with("mode", text("w"))
                .with("encoding", text("utf-8"))
                .with("newline", text("\n"))
                .with("delete", Val::Bool(false))
                .with("dir", temp_dir.clone())
                .with("prefix", text("hermes-command-"))
                .with("suffix", text(".sh")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            script = entered_3;
            let mut done_4 = block(async {
                quoted = call(
                    world,
                    "terminal_backends.local:_quote_bash_path",
                    Args::new([world.get(&script, "name").await?]),
                )
                .await?;
                world
                    .call(
                        &script,
                        "write",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("unset ");
                            shown_5 += &shown(
                                world,
                                &world
                                    .look_up("terminal_backends.local:_STAGED_COMMAND_VAR")
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str("; command rm -f -- ");
                            shown_5 += &shown(world, &quoted, ' ', "").await?;
                            shown_5.push_str("\n");
                            shown_5 += &shown(world, &cmd_string, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                    done_4 = block(async {
                        world.call(&script, "close", Args::default()).await?;
                        call(
                            world,
                            "os:unlink",
                            Args::new([world.get(&script, "name").await?]),
                        )
                        .await?;
                        return Err(error_6.clone());
                    })
                    .await;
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let unreadable = call(
            world,
            "shlex:quote",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("hermes: staged command ");
                shown_7 += &shown(world, &world.get(&script, "name").await?, ' ', "").await?;
                shown_7.push_str(" is missing or unreadable");
                Val::from(shown_7)
            }]),
        )
        .await?;
        let wrapper = {
            let mut shown_8 = String::new();
            shown_8.push_str("if ");
            shown_8 += &shown(
                world,
                &world
                    .look_up("terminal_backends.local:_STAGED_COMMAND_VAR")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("=\"$(< ");
            shown_8 += &shown(world, &quoted, ' ', "").await?;
            shown_8.push_str(")\"; then eval \"$");
            shown_8 += &shown(
                world,
                &world
                    .look_up("terminal_backends.local:_STAGED_COMMAND_VAR")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("\"; else printf '%s\\n' ");
            shown_8 += &shown(world, &unreadable, ' ', "").await?;
            shown_8.push_str(" >&2; (exit 126); fi");
            Val::from(shown_8)
        };
        Ok(Val::tuple([
            world.get(&script, "name").await?,
            wrapper.clone(),
        ]))
    })
}

/// `terminal_backends.local:_cwd_usable`
fn cwd_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok({
            let first_1 = call(world, "posixpath:isdir", Args::new([path.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "os:access",
                    Args::new([path.clone(), world.look_up("os:X_OK").await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.local:_resolve_safe_cwd`
fn resolve_safe_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut cwd = locals.take("cwd");
        cwd = call(
            world,
            "terminal_backends.local:_msys_to_windows_path",
            Args::new([cwd.clone()]),
        )
        .await?;
        if world.is_true(&cwd).await?
            && world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_cwd_usable",
                        Args::new([cwd.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(cwd.clone());
        }
        if world.is_true(&cwd).await?
            && world
                .is_true(&call(world, "posixpath:isdir", Args::new([cwd.clone()])).await?)
                .await?
        {
            world.call(&world.look_up("terminal_backends.local:logger").await?, "warning", Args::new([text("Configured terminal cwd %r exists but is not accessible to this user (uid=%s) — falling back to the nearest usable directory. If this is a gateway/cron process, check for root-owned paths leaking into terminal.cwd / TERMINAL_CWD (#65583)."), cwd.clone(), world.call(&call(world, "builtins:getattr", Args::new([world.look_up("os").await?, text("getuid"), world.closure("terminal_backends.local:_resolve_safe_cwd.<locals>.<lambda>", &[], resolve_safe_cwd_lambda, vec![], &[])])).await?, "__call__", Args::default()).await?])).await?;
        }
        let mut parent = if world.is_true(&cwd).await? {
            call(world, "posixpath:dirname", Args::new([cwd.clone()])).await?
        } else {
            text("")
        };
        while world.is_true(&parent).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_cwd_usable",
                        Args::new([parent.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            let next_parent = call(world, "posixpath:dirname", Args::new([parent.clone()])).await?;
            if equal(world, &next_parent, &parent).await? {
                return call(world, "tempfile:gettempdir", Args::default()).await;
            }
            parent = next_parent.clone();
        }
        Ok({
            let first_1 = parent.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "tempfile:gettempdir", Args::default()).await?
            }
        })
    })
}

/// `terminal_backends.local:_resolve_safe_cwd.<locals>.<lambda>`
fn resolve_safe_cwd_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("?")) })
}

/// `terminal_backends.local:_apply_profile_home`
fn apply_profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let apply_subprocess_home_env = world
            .look_up("hermes_constants:apply_subprocess_home_env")
            .await?;
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        let mut done_1 = block(async {
            let mut value = Val::None;
            if world
                .is_true(&{
                    value = world
                        .call(&get_hermes_home_override, "__call__", Args::default())
                        .await?;
                    value.clone()
                })
                .await?
            {
                put_item(world, &env, &text("HERMES_HOME"), value.clone()).await?;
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
        world
            .call(
                &apply_subprocess_home_env,
                "__call__",
                Args::new([env.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_inject_session_context_env`
fn inject_session_context_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let mut unset = Val::None;
        let mut var_map = Val::None;
        let mut bound_session_value = Val::None;
        let mut session_context_engaged = Val::None;
        let mut done_1 = block(async {
            unset = world.look_up("gateway.session_context:_UNSET").await?;
            var_map = world.look_up("gateway.session_context:_VAR_MAP").await?;
            bound_session_value = world
                .look_up("gateway.session_context:_bound_session_value")
                .await?;
            session_context_engaged = world
                .look_up("gateway.session_context:session_context_engaged")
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
        let engaged = world
            .call(&session_context_engaged, "__call__", Args::default())
            .await?;
        let mut value = Val::None;
        let mut each_3 = Each::of(world, &var_map).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let var_name = thing_4;
            value = world
                .call(
                    &bound_session_value,
                    "__call__",
                    Args::new([var_name.clone()]),
                )
                .await?;
            if !is_same(&value, &unset) {
                put_item(
                    world,
                    &env,
                    &var_name,
                    if value.is_none() {
                        text("")
                    } else {
                        call(world, "builtins:str", Args::new([value.clone()])).await?
                    },
                )
                .await?;
            } else if world.is_true(&engaged).await? {
                world
                    .call(&env, "pop", Args::new([var_name.clone(), Val::None]))
                    .await?;
            }
        }
        let resolve_session_env = world
            .look_up("hermes_cli.plugins_session_env:resolve_session_env")
            .await?;
        let mut plugin_env = Val::None;
        if world
            .is_true(&{
                plugin_env = world
                    .call(
                        &resolve_session_env,
                        "__call__",
                        Args::new([world
                            .call(
                                &env,
                                "get",
                                Args::new([text("HERMES_SESSION_ID"), text("")]),
                            )
                            .await?]),
                    )
                    .await?;
                plugin_env.clone()
            })
            .await?
        {
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "terminal_backends.local:_scrub_credentials",
                            Args::new([plugin_env.clone()])
                                .with("inherit_credentials", Val::Bool(false)),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let name = part_7;
                value = part_8;
                if value.is_none() {
                    world
                        .call(&env, "pop", Args::new([name.clone(), Val::None]))
                        .await?;
                } else {
                    put_item(world, &env, &name, value.clone()).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_filter_secret_env`
fn filter_secret_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let out = locals.take("out");
        let unwrap_force = locals.take("unwrap_force");
        let plugin_strip = locals.take("plugin_strip");
        let mut is_env_passthrough = Val::None;
        let mut resolve_passthrough_value = Val::None;
        let mut done_1 = block(async {
            is_env_passthrough = world
                .look_up("terminal_backends.env_passthrough:is_env_passthrough")
                .await?;
            resolve_passthrough_value = world
                .look_up("terminal_backends.env_passthrough:resolve_passthrough_value")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let [part_3, part_4] = unpack(
                        world,
                        &Val::tuple([
                            world.closure(
                                "terminal_backends.local:_filter_secret_env.<locals>.<lambda>",
                                &[],
                                filter_secret_env_lambda,
                                vec![Param {
                                    name: "_",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                            world.closure(
                                "terminal_backends.local:_filter_secret_env.<locals>.<lambda>",
                                &[],
                                filter_secret_env_lambda_2,
                                vec![
                                    Param {
                                        name: "_n",
                                        kind: "",
                                        default: None,
                                    },
                                    Param {
                                        name: "fb",
                                        kind: "",
                                        default: None,
                                    },
                                ],
                                &[],
                            ),
                        ]),
                    )
                    .await?;
                    is_env_passthrough = part_3;
                    resolve_passthrough_value = part_4;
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
        let plugin_strip_folded = call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &plugin_strip).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let k = thing_7;
                    all_5.push(world.call(&k, "upper", Args::default()).await?);
                }
                all_5
            })]),
        )
        .await?;
        let registered = call(
            world,
            "terminal_backends.local:_per_call_secret_env",
            Args::default(),
        )
        .await?;
        let plugin_secrets = call(
            world,
            "terminal_backends.local:plugin_secret_env",
            Args::default(),
        )
        .await?;
        let mut each_8 =
            Each::of(world, &world.call(&items, "items", Args::default()).await?).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            let mut key = part_10;
            let mut value = part_11;
            if world
                .is_true(
                    &world
                        .call(
                            &key,
                            "startswith",
                            Args::new([world
                                .look_up(
                                    "terminal_backends.local:_HERMES_PROVIDER_ENV_FORCE_PREFIX",
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?
            {
                if !world.is_true(&unwrap_force).await? {
                    continue;
                }
                key = item(
                    world,
                    &key,
                    &slice(
                        world,
                        call(
                            world,
                            "builtins:len",
                            Args::new([world
                                .look_up(
                                    "terminal_backends.local:_HERMES_PROVIDER_ENV_FORCE_PREFIX",
                                )
                                .await?]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_is_hermes_internal_secret",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    put_item(world, &out, &key, value.clone()).await?;
                }
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_is_hermes_internal_secret",
                        Args::new([key.clone()]),
                    )
                    .await?,
                )
                .await?
                || (contains(
                    world,
                    &plugin_strip_folded,
                    &world.call(&key, "upper", Args::default()).await?,
                )
                .await?)
            {
                continue;
            }
            let first_party = call(
                world,
                "terminal_backends.local:_is_terminal_first_party_env",
                Args::new([key.clone()]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_is_always_strip",
                        Args::new([key.clone()]),
                    )
                    .await?,
                )
                .await?
                && !world.is_true(&first_party).await?
            {
                continue;
            }
            let passthrough = world
                .call(&is_env_passthrough, "__call__", Args::new([key.clone()]))
                .await?;
            if (world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_is_provider_env_blocklisted",
                        Args::new([key.clone(), registered.clone()]),
                    )
                    .await?,
                )
                .await?
                || (contains(
                    world,
                    &plugin_secrets,
                    &world.call(&key, "upper", Args::default()).await?,
                )
                .await?))
                && !(world.is_true(&passthrough).await? || world.is_true(&first_party).await?)
            {
                continue;
            }
            if world.is_true(&passthrough).await? && !world.is_true(&first_party).await? {
                value = world
                    .call(
                        &resolve_passthrough_value,
                        "__call__",
                        Args::new([key.clone(), value.clone()]),
                    )
                    .await?;
            }
            if !value.is_none() {
                put_item(world, &out, &key, value.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_filter_secret_env.<locals>.<lambda>`
fn filter_secret_env_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `terminal_backends.local:_filter_secret_env.<locals>.<lambda>`
fn filter_secret_env_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let fb = locals.take("fb");
        Ok(fb.clone())
    })
}

/// `terminal_backends.local:_finalize_child_env`
fn finalize_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        call(
            world,
            "terminal_backends.local:_apply_profile_home",
            Args::new([env.clone()]),
        )
        .await?;
        call(
            world,
            "terminal_backends.local:_inject_session_context_env",
            Args::new([env.clone()]),
        )
        .await?;
        call(
            world,
            "terminal_backends.local:_strip_hermes_owned_pythonpath_and_runtime_markers",
            Args::new([env.clone()]),
        )
        .await?;
        call(
            world,
            "terminal_backends.local:strip_supervised_process_identity",
            Args::new([env.clone()]),
        )
        .await?;
        call(
            world,
            "terminal_backends.local:_apply_windows_msys_bash_env_defaults",
            Args::new([env.clone()]),
        )
        .await?;
        let delegated_child_subprocess_env = world
            .look_up("agent.delegation_context:delegated_child_subprocess_env")
            .await?;
        world
            .call(
                &delegated_child_subprocess_env,
                "__call__",
                Args::new([env.clone()]),
            )
            .await
    })
}

/// `terminal_backends.local:_scrubbed_env`
fn scrubbed_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let plugin_strip = locals.take("plugin_strip");
        let fix_path = locals.take("fix_path");
        let out = NewDict::default().done();
        let mut each_1 = Each::of(world, &parts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let items = part_3;
            let unwrap_force = part_4;
            call(
                world,
                "terminal_backends.local:_filter_secret_env",
                Args::new([
                    call(
                        world,
                        "terminal_backends.local:drop_bridge_markers",
                        Args::new(
                            [call(world, "builtins:dict", Args::new([items.clone()])).await?],
                        ),
                    )
                    .await?,
                    out.clone(),
                ])
                .with("unwrap_force", unwrap_force.clone())
                .with("plugin_strip", plugin_strip.clone()),
            )
            .await?;
        }
        let scoped_passthrough_additions = world
            .look_up("terminal_backends.env_passthrough:scoped_passthrough_additions")
            .await?;
        let strip_folded = set(world, {
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &plugin_strip).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let k = thing_7;
                all_5.push(world.call(&k, "upper", Args::default()).await?);
            }
            all_5
        })
        .await?;
        world
            .call(
                &out,
                "update",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &scoped_passthrough_additions,
                                        "__call__",
                                        Args::new([out.clone()]),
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
                            &strip_folded,
                            &world.call(&k, "upper", Args::default()).await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_8.push(Val::tuple([k.clone(), v.clone()]));
                    }
                    all_8
                })]),
            )
            .await?;
        let path_key = call(
            world,
            "terminal_backends.local:_path_env_key",
            Args::new([out.clone()]),
        )
        .await?;
        if !path_key.is_none() {
            put_item(
                world,
                &out,
                &path_key,
                call(
                    world,
                    "terminal_backends.local:_prepend_hermes_bin_dir",
                    Args::new([world
                        .call(
                            &fix_path,
                            "__call__",
                            Args::new([world
                                .call(&out, "get", Args::new([path_key.clone(), text("")]))
                                .await?]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
        }
        call(
            world,
            "terminal_backends.local:_finalize_child_env",
            Args::new([out.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:_sanitize_subprocess_env`
fn sanitize_subprocess_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_env = locals.take("base_env");
        let extra_env = locals.take("extra_env");
        call(
            world,
            "terminal_backends.local:_scrubbed_env",
            Args::new([
                list(vec![
                    Val::tuple([
                        {
                            let first_1 = base_env.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        Val::Bool(false),
                    ]),
                    Val::tuple([
                        {
                            let first_2 = extra_env.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        Val::Bool(true),
                    ]),
                ]),
                call(
                    world,
                    "terminal_backends.local:_plugin_terminal_env_strip_keys",
                    Args::default(),
                )
                .await?,
                world.closure(
                    "terminal_backends.local:_sanitize_subprocess_env.<locals>.<lambda>",
                    &[],
                    sanitize_subprocess_env_lambda,
                    vec![Param {
                        name: "p",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]),
        )
        .await
    })
}

/// `terminal_backends.local:_sanitize_subprocess_env.<locals>.<lambda>`
fn sanitize_subprocess_env_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let p = locals.take("p");
        Ok(p.clone())
    })
}

/// `terminal_backends.local:_terminal_env`
fn terminal_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let path_key = call(
            world,
            "terminal_backends.local:_path_env_key",
            Args::new([env.clone()]),
        )
        .await?;
        if !path_key.is_none() {
            put_item(
                world,
                &env,
                &path_key,
                call(
                    world,
                    "terminal_backends.local:_user_tools_first",
                    Args::new([item(world, &env, &path_key).await?]),
                )
                .await?,
            )
            .await?;
        }
        call(
            world,
            "terminal_backends.local:mark_turn_child_env",
            Args::new([env.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:hermes_subprocess_env`
fn hermes_subprocess_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let inherit_credentials = locals.take("inherit_credentials");
        let base_env = locals.take("base_env");
        let mut env = if !base_env.is_none() {
            call(world, "builtins:dict", Args::new([base_env.clone()])).await?
        } else {
            call(world, "os:environ.copy", Args::default()).await?
        };
        env = call(
            world,
            "terminal_backends.local:_scrub_credentials",
            Args::new([env.clone()]).with("inherit_credentials", inherit_credentials.clone()),
        )
        .await?;
        world
            .call(
                &env,
                "setdefault",
                Args::new([text("PYTHONUTF8"), text("1")]),
            )
            .await?;
        call(
            world,
            "terminal_backends.local:_finalize_child_env",
            Args::new([env.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:_scrub_credentials`
fn scrub_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let inherit_credentials = locals.take("inherit_credentials");
        let home_secrets = call(
            world,
            "terminal_backends.local:_home_adapter_secret_env",
            Args::default(),
        )
        .await?;
        let strip_folded = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &world
                        .look_up("terminal_backends.local:_ALWAYS_STRIP_FOLDED")
                        .await?,
                    &call(
                        world,
                        "terminal_backends.local:_plugin_terminal_env_strip_folded",
                        Args::default(),
                    )
                    .await?,
                )
                .await?,
                &home_secrets,
            )
            .await?,
            &call(
                world,
                "terminal_backends.local:_bootstrap_token_env_now",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let registered = op(
            world,
            Op::Or,
            &call(
                world,
                "terminal_backends.local:_registry_adapter_secret_env",
                Args::default(),
            )
            .await?,
            &call(
                world,
                "terminal_backends.local:_home_declared_key_env",
                Args::default(),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "terminal_backends.local:drop_bridge_markers",
            Args::new([env.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([env.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if (contains(
                world,
                &strip_folded,
                &world.call(&key, "upper", Args::default()).await?,
            )
            .await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_is_op_vault_auth",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    )
                    .await?
                || (!world.is_true(&inherit_credentials).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local:_is_provider_env_blocklisted",
                                Args::new([key.clone(), registered.clone()]),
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
                                Args::new([world
                                    .look_up(
                                        "terminal_backends.local:_HERMES_PROVIDER_ENV_FORCE_PREFIX",
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_is_hermes_internal_secret",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                remove_item(world, &env, &key).await?;
            }
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local:build_subprocess_env`
fn build_subprocess_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let inherit_profile_home = locals.take("inherit_profile_home");
        let scrub_secrets = locals.take("scrub_secrets");
        let extra = locals.take("extra");
        let strip_launch_profile = locals.take("strip_launch_profile");
        let env = if !base.is_none() {
            call(world, "builtins:dict", Args::new([base.clone()])).await?
        } else {
            call(world, "os:environ.copy", Args::default()).await?
        };
        if world.is_true(&strip_launch_profile).await? {
            call(
                world,
                "terminal_backends.local:strip_launch_profile_env",
                Args::new([env.clone()]),
            )
            .await?;
            let current_secret_scope = world
                .look_up("agent.secret_scope:current_secret_scope")
                .await?;
            let is_multiplex_active = world
                .look_up("agent.secret_scope:is_multiplex_active")
                .await?;
            if world
                .is_true(
                    &world
                        .call(&is_multiplex_active, "__call__", Args::default())
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &env,
                        "update",
                        Args::new([{
                            let first_1 = world
                                .call(&current_secret_scope, "__call__", Args::default())
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        }]),
                    )
                    .await?;
                call(
                    world,
                    "terminal_backends.local:restore_managed_env",
                    Args::new([env.clone()]),
                )
                .await?;
            }
        }
        if world.is_true(&scrub_secrets).await? {
            return call(
                world,
                "terminal_backends.local:_sanitize_subprocess_env",
                Args::new([
                    env.clone(),
                    if world.is_true(&extra).await? {
                        call(world, "builtins:dict", Args::new([extra.clone()])).await?
                    } else {
                        Val::None
                    },
                ]),
            )
            .await;
        }
        if world.is_true(&inherit_profile_home).await? {
            call(
                world,
                "terminal_backends.local:_apply_profile_home",
                Args::new([env.clone()]),
            )
            .await?;
        }
        if world.is_true(&extra).await? {
            world
                .call(&env, "update", Args::new([extra.clone()]))
                .await?;
        }
        call(
            world,
            "terminal_backends.local:strip_supervised_process_identity",
            Args::new([env.clone()]),
        )
        .await?;
        let delegated_child_subprocess_env = world
            .look_up("agent.delegation_context:delegated_child_subprocess_env")
            .await?;
        world
            .call(
                &delegated_child_subprocess_env,
                "__call__",
                Args::new([env.clone()]),
            )
            .await
    })
}

/// `terminal_backends.local:served_profile_child_env`
fn served_profile_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let target_home = locals.take("target_home");
        let inherit_credentials = locals.take("inherit_credentials");
        let own_profile = locals.take("own_profile");
        let template_env = locals.take("template_env");
        call(
            world,
            "terminal_backends.local:drop_deployment_stamps",
            Args::new([call(
                world,
                "terminal_backends.local:_profile_child_env",
                Args::new([
                    base.clone(),
                    target_home.clone(),
                    inherit_credentials.clone(),
                    own_profile.clone(),
                    template_env.clone(),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `terminal_backends.local:served_model_cli_env`
fn served_model_cli_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_ = call(
            world,
            "terminal_backends.local:get_hermes_home_override",
            Args::default(),
        )
        .await?;
        let target = {
            let first_1 = override_.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "terminal_backends.local:current_secret_scope_home",
                    Args::default(),
                )
                .await?
            }
        };
        if !(world.is_true(&target).await?
            && world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_is_routed_home",
                        Args::new([target.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return call(
                world,
                "terminal_backends.local:hermes_subprocess_env",
                Args::default().with("inherit_credentials", Val::Bool(true)),
            )
            .await;
        }
        let scope_2 = if world.is_true(&override_).await? {
            call(world, "contextlib:nullcontext", Args::default()).await?
        } else {
            call(
                world,
                "terminal_backends.local:bind_state",
                Args::new([call(
                    world,
                    "terminal_backends.local:scope_for_profile",
                    Args::new([target.clone()]),
                )
                .await?])
                .with(
                    "secrets",
                    call(
                        world,
                        "terminal_backends.local:current_secret_scope",
                        Args::default(),
                    )
                    .await?,
                )
                .with("terminal", Val::Bool(false)),
            )
            .await?
        };
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "terminal_backends.local:hermes_subprocess_env",
                    Args::default()
                        .with("inherit_credentials", Val::Bool(true))
                        .with(
                            "base_env",
                            call(
                                world,
                                "terminal_backends.local:served_profile_child_env",
                                Args::default()
                                    .with("target_home", target.clone())
                                    .with("inherit_credentials", Val::Bool(true)),
                            )
                            .await?,
                        ),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:drop_deployment_stamps`
fn drop_deployment_stamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &env).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key = thing_5;
                    if !(contains(
                        world,
                        &world
                            .look_up("terminal_backends.local:DEPLOYMENT_STAMP_ENV")
                            .await?,
                        &world.call(&key, "upper", Args::default()).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(key.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            remove_item(world, &env, &name).await?;
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local:_profile_child_env`
fn profile_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let target_home = locals.take("target_home");
        let inherit_credentials = locals.take("inherit_credentials");
        let own_profile = locals.take("own_profile");
        let template_env = locals.take("template_env");
        let unscopedsecreterror = world
            .look_up("agent.secret_scope:UnscopedSecretError")
            .await?;
        let build_profile_secret_scope = world
            .look_up("agent.secret_scope:build_profile_secret_scope")
            .await?;
        let current_secret_scope = world
            .look_up("agent.secret_scope:current_secret_scope")
            .await?;
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        let apply_scratch_tmp_env = world
            .look_up("hermes_constants:apply_scratch_tmp_env")
            .await?;
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        let env = if !base.is_none() {
            call(world, "builtins:dict", Args::new([base.clone()])).await?
        } else {
            call(
                world,
                "terminal_backends.local:hermes_subprocess_env",
                Args::default().with("inherit_credentials", inherit_credentials.clone()),
            )
            .await?
        };
        if !base.is_none() {
            call(
                world,
                "terminal_backends.local:strip_supervised_process_identity",
                Args::new([env.clone()]),
            )
            .await?;
        }
        let target = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = target_home.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = world
                            .call(&get_hermes_home_override, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }
                }
            }]),
        )
        .await?;
        let routed = {
            let first_3 = call(world, "builtins:bool", Args::new([target.clone()])).await?;
            if world.is_true(&first_3).await? {
                if own_profile.is_none() {
                    call(
                        world,
                        "terminal_backends.local:_is_routed_home",
                        Args::new([target.clone()]),
                    )
                    .await?
                } else {
                    Val::Bool(!world.is_true(&own_profile).await?)
                }
            } else {
                first_3
            }
        };
        if world.is_true(&target).await? {
            put_item(world, &env, &text("HERMES_HOME"), target.clone()).await?;
            world
                .call(&apply_scratch_tmp_env, "__call__", Args::new([env.clone()]))
                .await?;
            if world.is_true(&routed).await? {
                call(
                    world,
                    "terminal_backends.local:strip_launch_profile_env",
                    Args::new([env.clone(), target.clone()]).with("routed", Val::Bool(true)),
                )
                .await?;
                call(
                    world,
                    "terminal_backends.local:_scrub_credentials",
                    Args::new([env.clone()]).with("inherit_credentials", Val::Bool(false)),
                )
                .await?;
            }
        }
        if world.is_true(&inherit_credentials).await? {
            let mut secrets = Val::None;
            if world.is_true(&target).await? {
                secrets = world
                    .call(
                        &build_profile_secret_scope,
                        "__call__",
                        Args::new([call(
                            world,
                            "terminal_backends.local:Path",
                            Args::new([target.clone()]),
                        )
                        .await?])
                        .with("process_home", own_profile.clone())
                        .with("template_env", template_env.clone()),
                    )
                    .await?;
            } else {
                secrets = world
                    .call(&current_secret_scope, "__call__", Args::default())
                    .await?;
                if secrets.is_none()
                    && world
                        .is_true(
                            &world
                                .call(&is_multiplex_active, "__call__", Args::default())
                                .await?,
                        )
                        .await?
                {
                    return Err(raised(world, &world.call(&unscopedsecreterror, "__call__", Args::new([text(""), text("served_profile_child_env(inherit_credentials=True) called with no target home and no profile secret scope bound while multiplexing is on; the child would inherit the launch profile's credentials. Bind the profile scope (or pass target_home) at the spawn site.")])).await?).await);
                }
            }
            world
                .call(
                    &env,
                    "update",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &world
                                .call(
                                    &{
                                        let first_7 = secrets.clone();
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_8, part_9] = unpack(world, &thing_6).await?;
                            let k = part_8;
                            let v = part_9;
                            if !!v.is_none() {
                                continue;
                            }
                            all_4.push(Val::tuple([k.clone(), v.clone()]));
                        }
                        all_4
                    })]),
                )
                .await?;
            if !(world
                .is_true(&if world.is_true(&target).await? {
                    routed.clone()
                } else {
                    Val::Bool(!secrets.is_none())
                })
                .await?)
            {
                call(
                    world,
                    "terminal_backends.local:_restore_bootstrap_tokens",
                    Args::new([
                        env.clone(),
                        if base.is_none() {
                            world.look_up("os:environ").await?
                        } else {
                            base.clone()
                        },
                    ]),
                )
                .await?;
            }
        }
        call(
            world,
            "terminal_backends.local:_carry_bridge_markers",
            Args::new([
                env.clone(),
                if !base.is_none() {
                    base.clone()
                } else {
                    world.look_up("os:environ").await?
                },
            ])
            .with("own_profile", Val::Bool(!world.is_true(&routed).await?)),
        )
        .await?;
        Ok(env.clone())
    })
}

/// `terminal_backends.local:keep_deployment_stamps`
fn keep_deployment_stamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let mut source = locals.take("source");
        source = if source.is_none() {
            world.look_up("os:environ").await?
        } else {
            source.clone()
        };
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("terminal_backends.local:DEPLOYMENT_STAMP_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if world
                .is_true(
                    &world
                        .call(&source, "get", Args::new([name.clone()]))
                        .await?,
                )
                .await?
                && !(world
                    .is_true(&world.call(&env, "get", Args::new([name.clone()])).await?)
                    .await?)
            {
                put_item(world, &env, &name, item(world, &source, &name).await?).await?;
            }
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local:_carry_bridge_markers`
fn carry_bridge_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let source = locals.take("source");
        let own_profile = locals.take("own_profile");
        let mut key = Val::None;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &env).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let k = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&k, "upper", Args::default()).await?,
                                    "startswith",
                                    Args::new([world
                                        .look_up(
                                            "terminal_backends.local:BRIDGED_ENV_MARKER_PREFIX",
                                        )
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(k.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            key = thing_2;
            remove_item(world, &env, &key).await?;
        }
        if !world.is_true(&own_profile).await? {
            return Ok(Val::None);
        }
        let mut each_6 =
            Each::of(world, &world.call(&source, "items", Args::default()).await?).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            key = part_8;
            let digest = part_9;
            let name = item(
                world,
                &key,
                &slice(
                    world,
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("terminal_backends.local:BRIDGED_ENV_MARKER_PREFIX")
                            .await?]),
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &key,
                            "startswith",
                            Args::new([world
                                .look_up("terminal_backends.local:BRIDGED_ENV_MARKER_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?
                && world.is_true(&name).await?
                && (equal(
                    world,
                    &call(
                        world,
                        "terminal_backends.local:bridged_env_digest",
                        Args::new([world.call(&env, "get", Args::new([name.clone()])).await?]),
                    )
                    .await?,
                    &digest,
                )
                .await?)
            {
                put_item(world, &env, &key, digest.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_restore_bootstrap_tokens`
fn restore_bootstrap_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let source = locals.take("source");
        let names = call(
            world,
            "terminal_backends.local:_bootstrap_token_env_now",
            Args::default(),
        )
        .await?;
        let mut each_1 =
            Each::of(world, &world.call(&source, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if ((contains(
                world,
                &names,
                &world.call(&key, "upper", Args::default()).await?,
            )
            .await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_is_op_vault_auth",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                && (!contains(world, &env, &key).await?)
                && world.is_true(&value).await?
            {
                put_item(world, &env, &key, value.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:gateway_child_env`
fn gateway_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_home = locals.take("target_home");
        let base = locals.take("base");
        let source = if base.is_none() {
            world.look_up("os:environ").await?
        } else {
            base.clone()
        };
        let env = call(
            world,
            "terminal_backends.local:keep_deployment_stamps",
            Args::new([
                call(
                    world,
                    "terminal_backends.local:_profile_child_env",
                    Args::new([base.clone(), target_home.clone(), Val::Bool(true)]),
                )
                .await?,
                source.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "terminal_backends.local:keep_launch_login_name",
            Args::new([env.clone(), target_home.clone(), source.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:keep_launch_login_name`
fn keep_launch_login_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let target_home = locals.take("target_home");
        let mut source = locals.take("source");
        source = if source.is_none() {
            world.look_up("os:environ").await?
        } else {
            source.clone()
        };
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.local:_is_routed_home",
                    Args::new([target_home.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(env.clone());
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("terminal_backends.local:DASHBOARD_LAUNCH_LOGIN_ENV")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if world
                .is_true(
                    &world
                        .call(&source, "get", Args::new([name.clone()]))
                        .await?,
                )
                .await?
                && !(world
                    .is_true(&world.call(&env, "get", Args::new([name.clone()])).await?)
                    .await?)
            {
                put_item(world, &env, &name, item(world, &source, &name).await?).await?;
            }
        }
        call(
            world,
            "terminal_backends.local:_restore_bootstrap_tokens",
            Args::new([env.clone(), source.clone()]),
        )
        .await?;
        Ok(env.clone())
    })
}

/// `terminal_backends.local:host_gateway_child_env`
fn host_gateway_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        call(
            world,
            "terminal_backends.local:gateway_child_env",
            Args::new([
                world
                    .call(&get_default_hermes_root, "__call__", Args::default())
                    .await?,
                base.clone(),
            ]),
        )
        .await
    })
}

/// `terminal_backends.local:_is_routed_home`
fn is_routed_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_home = locals.take("target_home");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:is_process_home",
                        Args::new([call(
                            world,
                            "terminal_backends.local:Path",
                            Args::new([target_home.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `terminal_backends.local:strip_launch_profile_env`
fn strip_launch_profile_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let target_home = locals.take("target_home");
        let routed = locals.take("routed");
        let bridged_terminal = locals.take("bridged_terminal");
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        let get_routing_process_hermes_home = world
            .look_up("hermes_constants:get_routing_process_hermes_home")
            .await?;
        let target = {
            let first_1 = target_home.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&get_hermes_home_override, "__call__", Args::default())
                    .await?
            }
        };
        if !world.is_true(&target).await?
            || !(world
                .is_true(&if routed.is_none() {
                    call(
                        world,
                        "terminal_backends.local:_is_routed_home",
                        Args::new([target.clone()]),
                    )
                    .await?
                } else {
                    routed.clone()
                })
                .await?)
        {
            return Ok(env.clone());
        }
        let launch_home = world
            .call(
                &get_routing_process_hermes_home,
                "__call__",
                Args::default(),
            )
            .await?;
        let terminal_config_env_map = world
            .look_up("hermes_cli.config:TERMINAL_CONFIG_ENV_MAP")
            .await?;
        let deployment_env_names = world
            .look_up("hermes_cli.config_backend:deployment_env_names")
            .await?;
        let launch_dotenv_keys = world
            .look_up("hermes_cli.env_loader:launch_dotenv_keys")
            .await?;
        let managed_dotenv_keys = world
            .look_up("hermes_cli.env_loader:managed_dotenv_keys")
            .await?;
        let source_supplied_names = world
            .look_up("hermes_cli.env_loader:source_supplied_names")
            .await?;
        let managed_names = op(
            world,
            Op::Or,
            &set(world, {
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&managed_dotenv_keys, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let key_2 = thing_4;
                    all_2.push(world.call(&key_2, "upper", Args::default()).await?);
                }
                all_2
            })
            .await?,
            &call(
                world,
                "builtins:set",
                Args::new([world
                    .call(&deployment_env_names, "__call__", Args::default())
                    .await?]),
            )
            .await?,
        )
        .await?;
        let residue_names = op(
            world,
            Op::Sub,
            &set(world, {
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &call(
                                    world,
                                    "builtins:set",
                                    Args::new([call(
                                        world,
                                        "terminal_backends.local:load_env_file",
                                        Args::new([op(
                                            world,
                                            Op::Div,
                                            &launch_home,
                                            &text(".env"),
                                        )
                                        .await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                &call(
                                    world,
                                    "builtins:set",
                                    Args::new([world
                                        .call(&launch_dotenv_keys, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?,
                            &if world.is_true(&bridged_terminal).await? {
                                call(
                                    world,
                                    "builtins:set",
                                    Args::new([world
                                        .call(&terminal_config_env_map, "values", Args::default())
                                        .await?]),
                                )
                                .await?
                            } else {
                                call(world, "builtins:set", Args::default()).await?
                            },
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([world
                                .call(&source_supplied_names, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let key_2 = thing_7;
                    if !(!(world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local:is_global_env",
                                Args::new([world.call(&key_2, "upper", Args::default()).await?]),
                            )
                            .await?,
                        )
                        .await?)
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &world.call(&key_2, "upper", Args::default()).await?,
                                        "startswith",
                                        Args::new([text("TERMINAL_")]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_5.push(world.call(&key_2, "upper", Args::default()).await?);
                }
                all_5
            })
            .await?,
            &managed_names,
        )
        .await?;
        call(
            world,
            "terminal_backends.local:drop_bridge_markers",
            Args::new([env.clone()]),
        )
        .await?;
        let mut each_8 = Each::of(
            world,
            &list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &env).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let k = thing_12;
                    if !(contains(
                        world,
                        &residue_names,
                        &world.call(&k, "upper", Args::default()).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_10.push(k.clone());
                }
                all_10
            }),
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let key = thing_9;
            remove_item(world, &env, &key).await?;
        }
        call(
            world,
            "terminal_backends.local:strip_profile_gate_env",
            Args::new([env.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:restore_managed_env`
fn restore_managed_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let managed_dotenv_keys = world
            .look_up("hermes_cli.env_loader:managed_dotenv_keys")
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&managed_dotenv_keys, "__call__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if contains(world, &world.look_up("os:environ").await?, &key).await? {
                put_item(
                    world,
                    &env,
                    &key,
                    item(world, &world.look_up("os:environ").await?, &key).await?,
                )
                .await?;
            }
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local:_find_bash`
fn find_bash(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pm = world.look_up("pm").await?;
        let bash = world
            .call(&world.get(&pm, "shell").await?, "bash", Args::default())
            .await?;
        if world.is_true(&bash).await? {
            return Ok(bash.clone());
        }
        return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("No shell found. Hermes needs bash (Git for Windows on Windows). Run `hermes pm install` or reinstall the bundle.")])).await?).await);
    })
}

/// `terminal_backends.local:_git_bash_bin_dirs`
fn git_bash_bin_dirs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .look_up("terminal_backends.local:_git_bash_bin_dirs_cache")
            .await?
            .is_none()
        {
            put_global(
                world,
                "terminal_backends.local",
                "_git_bash_bin_dirs_cache",
                if world
                    .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                    .await?
                {
                    call(
                        world,
                        "terminal_backends.local:_compute_git_bash_bin_dirs",
                        Args::default(),
                    )
                    .await?
                } else {
                    list(vec![])
                },
            )
            .await?;
        }
        world
            .look_up("terminal_backends.local:_git_bash_bin_dirs_cache")
            .await
    })
}

/// `terminal_backends.local:_compute_git_bash_bin_dirs`
fn compute_git_bash_bin_dirs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut bash = Val::None;
        let mut done_1 = block(async {
            bash = call(world, "terminal_backends.local:_find_bash", Args::default()).await?;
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
        let parent = call(
            world,
            "posixpath:dirname",
            Args::new([call(world, "posixpath:dirname", Args::new([bash.clone()])).await?]),
        )
        .await?;
        let root = if equal(
            world,
            &world
                .call(
                    &call(world, "posixpath:basename", Args::new([parent.clone()])).await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("usr"),
        )
        .await?
        {
            call(world, "posixpath:dirname", Args::new([parent.clone()])).await?
        } else {
            parent.clone()
        };
        let subs = Val::tuple([
            text("ucrt64/bin"),
            text("clangarm64/bin"),
            text("mingw64/bin"),
            text("mingw32/bin"),
            text("usr/local/bin"),
            text("usr/bin"),
            text("bin"),
        ]);
        let dirs = world
            .iterator(&list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &subs).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let sub = thing_5;
                    all_3.push(
                        call(
                            world,
                            "posixpath:join",
                            Args::new([root.clone()])
                                .all(
                                    &world.call(&sub, "split", Args::new([text("/")])).await?,
                                    world,
                                )
                                .await?,
                        )
                        .await?,
                    );
                }
                all_3
            }))
            .await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &dirs).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let d = thing_8;
                            if !(world
                                .is_true(
                                    &call(world, "posixpath:isdir", Args::new([d.clone()])).await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_6.push(d.clone());
                        }
                        all_6
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `terminal_backends.local:_prepend_missing_path_entries`
fn prepend_missing_path_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing_path = locals.take("existing_path");
        let dirs = locals.take("dirs");
        let entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &existing_path,
                        "split",
                        Args::new([world.look_up("os:pathsep").await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                if !world.is_true(&e).await? {
                    continue;
                }
                all_1.push(e.clone());
            }
            all_1
        });
        let missing = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &dirs).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let d = thing_6;
                if !(!contains(world, &entries, &d).await?) {
                    continue;
                }
                all_4.push(d.clone());
            }
            all_4
        });
        Ok(if world.is_true(&missing).await? {
            call(
                world,
                "os:pathsep.join",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    all_7.extend(world.items(&missing).await?);
                    all_7.extend(world.items(&entries).await?);
                    all_7
                })]),
            )
            .await?
        } else {
            existing_path.clone()
        })
    })
}

/// `terminal_backends.local:_user_tools_first`
fn user_tools_first(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing_path = locals.take("existing_path");
        let user_facing_path = world.look_up("pm.user_facing:user_facing_path").await?;
        let path = world
            .call(
                &user_facing_path,
                "__call__",
                Args::new([existing_path.clone()]),
            )
            .await?;
        let bash_dirs = call(
            world,
            "terminal_backends.local:_git_bash_bin_dirs",
            Args::default(),
        )
        .await?;
        let keys = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &bash_dirs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let d = thing_3;
                all_1.push(call(world, "posixpath:normcase", Args::new([d.clone()])).await?);
            }
            all_1
        })
        .await?;
        let rest = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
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
            while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if !(world.is_true(&p).await?
                    && (!contains(
                        world,
                        &keys,
                        &call(world, "posixpath:normcase", Args::new([p.clone()])).await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_4.push(p.clone());
            }
            all_4
        });
        Ok(if world.is_true(&bash_dirs).await? {
            call(
                world,
                "os:pathsep.join",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    all_7.extend(world.items(&bash_dirs).await?);
                    all_7.extend(world.items(&rest).await?);
                    all_7
                })]),
            )
            .await?
        } else {
            path.clone()
        })
    })
}

/// `terminal_backends.local:_find_shell`
fn find_shell(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_shell = if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            text("")
        } else {
            call(world, "os:environ.get", Args::new([text("SHELL")])).await?
        };
        if world.is_true(&user_shell).await?
            && world
                .is_true(&call(world, "posixpath:isfile", Args::new([user_shell.clone()])).await?)
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "os:access",
                        Args::new([user_shell.clone(), world.look_up("os:X_OK").await?]),
                    )
                    .await?,
                )
                .await?
            && (contains(
                world,
                &world
                    .look_up("terminal_backends.local:_SPAWN_COMPATIBLE_SHELLS")
                    .await?,
                &world
                    .get(
                        &call(
                            world,
                            "terminal_backends.local:Path",
                            Args::new([user_shell.clone()]),
                        )
                        .await?,
                        "name",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(user_shell.clone());
        }
        call(world, "terminal_backends.local:_find_bash", Args::default()).await
    })
}

/// `terminal_backends.local:_resolve_hermes_bin_dir`
fn resolve_hermes_bin_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !is_same(
            &world
                .look_up("terminal_backends.local:_HERMES_BIN_DIR")
                .await?,
            &world.look_up("terminal_backends.local:_SENTINEL").await?,
        ) {
            return Ok(
                if world
                    .is_instance(
                        &world
                            .look_up("terminal_backends.local:_HERMES_BIN_DIR")
                            .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
                {
                    world
                        .look_up("terminal_backends.local:_HERMES_BIN_DIR")
                        .await?
                } else {
                    Val::None
                },
            );
        }
        let payload_command_dir = world.look_up("pm.environments:payload_command_dir").await?;
        let payload_dir = world
            .call(
                &payload_command_dir,
                "__call__",
                Args::new([call(
                    world,
                    "terminal_backends.local:Path",
                    Args::new([call(
                        world,
                        "terminal_backends.local:project_root_str",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
        if !payload_dir.is_none()
            && world
                .is_true(&world.call(&payload_dir, "is_dir", Args::default()).await?)
                .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    call(world, "builtins:str", Args::new([payload_dir.clone()])).await?,
                    Val::Bool(true),
                ]),
            )
            .await?;
            put_global(world, "terminal_backends.local", "_HERMES_BIN_DIR", part_1).await?;
            put_global(
                world,
                "terminal_backends.local",
                "_HERMES_BIN_DIR_IS_PAYLOAD",
                part_2,
            )
            .await?;
            return world
                .look_up("terminal_backends.local:_HERMES_BIN_DIR")
                .await;
        }
        let which = call(world, "shutil:which", Args::new([text("hermes")])).await?;
        let argv0 = if world.is_true(&world.look_up("sys:argv").await?).await? {
            item(world, &world.look_up("sys:argv").await?, &Val::Int(0)).await?
        } else {
            text("")
        };
        let base = world
            .call(
                &call(world, "posixpath:basename", Args::new([argv0.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let exe_dir = if world
            .is_true(&world.look_up("sys:executable").await?)
            .await?
        {
            call(
                world,
                "posixpath:dirname",
                Args::new([world.look_up("sys:executable").await?]),
            )
            .await?
        } else {
            text("")
        };
        let shim = if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            text("hermes.exe")
        } else {
            text("hermes")
        };
        let mut candidate = Val::None;
        if world.is_true(&which).await? {
            candidate = call(world, "posixpath:dirname", Args::new([which.clone()])).await?;
        } else if world
            .is_true(&call(world, "posixpath:isabs", Args::new([argv0.clone()])).await?)
            .await?
            && ((equal(world, &base, &text("hermes")).await?)
                || world
                    .is_true(
                        &world
                            .call(&base, "startswith", Args::new([text("hermes.")]))
                            .await?,
                    )
                    .await?)
            && world
                .is_true(&call(world, "posixpath:isfile", Args::new([argv0.clone()])).await?)
                .await?
        {
            candidate = call(world, "posixpath:dirname", Args::new([argv0.clone()])).await?;
        } else {
            candidate = if world.is_true(&exe_dir).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "posixpath:isfile",
                            Args::new([call(
                                world,
                                "posixpath:join",
                                Args::new([exe_dir.clone(), shim.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                exe_dir.clone()
            } else {
                Val::None
            };
        }
        put_global(
            world,
            "terminal_backends.local",
            "_HERMES_BIN_DIR",
            if world.is_true(&candidate).await?
                && world
                    .is_true(&call(world, "posixpath:isdir", Args::new([candidate.clone()])).await?)
                    .await?
            {
                candidate.clone()
            } else {
                Val::None
            },
        )
        .await?;
        put_global(
            world,
            "terminal_backends.local",
            "_HERMES_BIN_DIR_IS_PAYLOAD",
            Val::Bool(false),
        )
        .await?;
        world
            .look_up("terminal_backends.local:_HERMES_BIN_DIR")
            .await
    })
}

/// `terminal_backends.local:_prepend_hermes_bin_dir`
fn prepend_hermes_bin_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing_path = locals.take("existing_path");
        let bin_dir = call(
            world,
            "terminal_backends.local:_resolve_hermes_bin_dir",
            Args::default(),
        )
        .await?;
        if world.is_true(&bin_dir).await?
            && world
                .is_true(
                    &world
                        .look_up("terminal_backends.local:_HERMES_BIN_DIR_IS_PAYLOAD")
                        .await?,
                )
                .await?
        {
            let rest = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &existing_path,
                            "split",
                            Args::new([world.look_up("os:pathsep").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let entry = thing_3;
                    if !(world.is_true(&entry).await? && (!equal(world, &entry, &bin_dir).await?)) {
                        continue;
                    }
                    all_1.push(entry.clone());
                }
                all_1
            });
            return call(
                world,
                "os:pathsep.join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    all_4.push(bin_dir.clone());
                    all_4.extend(world.items(&rest).await?);
                    all_4
                })]),
            )
            .await;
        }
        call(
            world,
            "terminal_backends.local:_prepend_missing_path_entries",
            Args::new([
                existing_path.clone(),
                if world.is_true(&bin_dir).await? {
                    list(vec![bin_dir.clone()])
                } else {
                    list(vec![])
                },
            ]),
        )
        .await
    })
}

/// `terminal_backends.local:_managed_runtime_path_entries`
fn managed_runtime_path_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let pm = world.look_up("pm").await?;
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let env = world
                .call(
                    &pm,
                    "env_for",
                    Args::new([text("npm")]).with("base_env", {
                        let new_2 = NewDict::default();
                        new_2.put(text("PATH"), text(""));
                        new_2.done()
                    }),
                )
                .await?;
            let managed = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(&env, "get", Args::new([text("PATH"), text("")]))
                                .await?,
                            "split",
                            Args::new([world.look_up("os:pathsep").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let d = thing_5;
                    if !world.is_true(&d).await? {
                        continue;
                    }
                    all_3.push(
                        call(
                            world,
                            "terminal_backends.local:Path",
                            Args::new([d.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            });
            let candidates = list({
                let mut all_6 = Vec::new();
                all_6.extend(world.items(&managed).await?);
                all_6.push(
                    op(
                        world,
                        Op::Div,
                        &world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?,
                        &text("bin"),
                    )
                    .await?,
                );
                all_6
            });
            return Ok(Flow::Return(list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &candidates).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let d = thing_9;
                    if !(world
                        .is_true(&world.call(&d, "is_dir", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_7.push(call(world, "builtins:str", Args::new([d.clone()])).await?);
                }
                all_7
            })));
        })
        .await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_user_local_bin_entries`
fn user_local_bin_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let local_bin = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("terminal_backends.local:Path").await?,
                        "home",
                        Args::default(),
                    )
                    .await?,
                &text(".local"),
            )
            .await?,
            &text("bin"),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(&world.call(&local_bin, "is_dir", Args::default()).await?)
                    .await?
                {
                    list(vec![
                        call(world, "builtins:str", Args::new([local_bin.clone()])).await?,
                    ])
                } else {
                    list(vec![])
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_append_missing_sane_path_entries`
fn append_missing_sane_path_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing_path = locals.take("existing_path");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            return Ok(existing_path.clone());
        }
        let ordered_ = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(&existing_path, "split", Args::new([text(":")]))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let entry = thing_3;
                        if !world.is_true(&entry).await? {
                            continue;
                        }
                        all_1.push(entry.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        world
            .call(
                &ordered_,
                "update",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            all_4.extend(
                                world
                                    .items(
                                        &world
                                            .call(
                                                &world
                                                    .look_up("terminal_backends.local:_SANE_PATH")
                                                    .await?,
                                                "split",
                                                Args::new([text(":")]),
                                            )
                                            .await?,
                                    )
                                    .await?,
                            );
                            all_4.extend(
                                world
                                    .items(
                                        &call(
                                            world,
                                            "terminal_backends.local:_managed_runtime_path_entries",
                                            Args::default(),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_4.extend(
                                world
                                    .items(
                                        &call(
                                            world,
                                            "terminal_backends.local:_user_local_bin_entries",
                                            Args::default(),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_4
                        })]),
                    )
                    .await?]),
            )
            .await?;
        world
            .call(&text(":"), "join", Args::new([ordered_.clone()]))
            .await
    })
}

/// `terminal_backends.local:_apply_windows_msys_bash_env_defaults`
fn apply_windows_msys_bash_env_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            world
                .call(
                    &env,
                    "setdefault",
                    Args::new([text("MSYS_NO_PATHCONV"), text("1")]),
                )
                .await?;
            world
                .call(
                    &env,
                    "setdefault",
                    Args::new([text("MSYS2_ARG_CONV_EXCL"), text("*")]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_path_env_key`
fn path_env_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_env = locals.take("run_env");
        Ok(
            if world
                .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                .await?
            {
                {
                    let mut found_1 = None;
                    let mut each_3 = Each::of(world, &run_env).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        if !(equal(
                            world,
                            &world.call(&k, "upper", Args::default()).await?,
                            &text("PATH"),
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
                }
            } else {
                text("PATH")
            },
        )
    })
}

/// `terminal_backends.local:routed_terminal_base`
fn routed_terminal_base(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = call(
            world,
            "terminal_backends.local:strip_launch_profile_env",
            Args::new([call(world, "os:environ.copy", Args::default()).await?]),
        )
        .await?;
        let current_secret_scope = world
            .look_up("agent.secret_scope:current_secret_scope")
            .await?;
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        if world
            .is_true(
                &world
                    .call(&is_multiplex_active, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &base,
                    "update",
                    Args::new([{
                        let new_1 = NewDict::default();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .call(
                                    &{
                                        let first_4 = world
                                            .call(
                                                &current_secret_scope,
                                                "__call__",
                                                Args::default(),
                                            )
                                            .await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_3).await?;
                            let k = part_5;
                            let v = part_6;
                            if !(!(world
                                .is_true(
                                    &call(
                                        world,
                                        "terminal_backends.local:_is_terminal_first_party_env",
                                        Args::new([k.clone()]),
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            new_1.put(k.clone(), v.clone());
                        }
                        new_1.done()
                    }]),
                )
                .await?;
            call(
                world,
                "terminal_backends.local:restore_managed_env",
                Args::new([base.clone()]),
            )
            .await?;
        }
        Ok(base.clone())
    })
}

/// `terminal_backends.local:_make_run_env`
fn make_run_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let toolchain_environ = world
            .look_up("agent.session_client_env:toolchain_environ")
            .await?;
        let base = call(
            world,
            "terminal_backends.local:routed_terminal_base",
            Args::default(),
        )
        .await?;
        let run_env = call(
            world,
            "terminal_backends.local:_scrubbed_env",
            Args::new([
                list(vec![Val::tuple([
                    call(
                        world,
                        "builtins:dict",
                        Args::new([op(
                            world,
                            Op::Or,
                            &world
                                .call(&toolchain_environ, "__call__", Args::new([base.clone()]))
                                .await?,
                            &env,
                        )
                        .await?]),
                    )
                    .await?,
                    Val::Bool(true),
                ])]),
                call(
                    world,
                    "terminal_backends.local:_plugin_terminal_env_strip_keys",
                    Args::default(),
                )
                .await?,
                world.closure(
                    "terminal_backends.local:_make_run_env.<locals>.<lambda>",
                    &[],
                    make_run_env_lambda,
                    vec![Param {
                        name: "p",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]),
        )
        .await?;
        let mut published = Val::None;
        let mut done_1 = block(async {
            let host_published_env = world
                .look_up("bots.desktop.runtime:host_published_env")
                .await?;
            published = world
                .call(&host_published_env, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    published = NewDict::default().done();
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
        if world.is_true(&published).await? {
            world
                .call(&run_env, "update", Args::new([published.clone()]))
                .await?;
            world
                .call(
                    &run_env,
                    "pop",
                    Args::new([text("WAYLAND_DISPLAY"), Val::None]),
                )
                .await?;
        }
        call(
            world,
            "terminal_backends.local:mark_turn_child_env",
            Args::new([run_env.clone()]),
        )
        .await?;
        Ok(run_env.clone())
    })
}

/// `terminal_backends.local:_make_run_env.<locals>.<lambda>`
fn make_run_env_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok(call(
            world,
            "terminal_backends.local:_user_tools_first",
            Args::new([call(
                world,
                "terminal_backends.local:_append_missing_sane_path_entries",
                Args::new([p.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `terminal_backends.local:_read_terminal_shell_init_config`
fn read_terminal_shell_init_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let terminal_cfg = {
                let first_2 = world
                    .call(
                        &{
                            let first_3 = world
                                .call(&load_config, "__call__", Args::default())
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("terminal")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            let mut files = {
                let first_4 = world
                    .call(&terminal_cfg, "get", Args::new([text("shell_init_files")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            };
            if !(world
                .is_instance(&files, &world.name("builtins:list")?)
                .await?)
            {
                files = list(vec![]);
            }
            return Ok(Flow::Return(Val::tuple([
                list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &files).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let f = thing_7;
                        if !world.is_true(&f).await? {
                            continue;
                        }
                        all_5.push(call(world, "builtins:str", Args::new([f.clone()])).await?);
                    }
                    all_5
                }),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &terminal_cfg,
                            "get",
                            Args::new([text("auto_source_bashrc"), Val::Bool(true)]),
                        )
                        .await?]),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([list(vec![]), Val::Bool(true)])));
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

/// `terminal_backends.local:_resolve_shell_init_files`
fn resolve_shell_init_files(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "terminal_backends.local:_read_terminal_shell_init_config",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let explicit = part_1;
        let auto_bashrc = part_2;
        let candidates = {
            let first_3 = explicit.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                if world.is_true(&auto_bashrc).await?
                    && !(world
                        .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                        .await?)
                {
                    list(vec![
                        text("~/.profile"),
                        text("~/.bash_profile"),
                        text("~/.bashrc"),
                    ])
                } else {
                    list(vec![])
                }
            }
        };
        let resolved = list(vec![]);
        let mut path = Val::None;
        let mut each_4 = Each::of(world, &candidates).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let raw = thing_5;
            let mut done_6 = block(async {
                path = call(
                    world,
                    "posixpath:expandvars",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([raw.clone()])).await?,
                    ]),
                )
                .await?;
                if world.is_true(&path).await?
                    && world
                        .is_true(&call(world, "posixpath:isfile", Args::new([path.clone()])).await?)
                        .await?
                {
                    world
                        .call(&resolved, "append", Args::new([path.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        return Ok(Flow::Continue);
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
        Ok(resolved.clone())
    })
}

/// `terminal_backends.local:_prepend_shell_init`
fn prepend_shell_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_string = locals.take("cmd_string");
        let files = locals.take("files");
        if !world.is_true(&files).await? {
            return Ok(cmd_string.clone());
        }
        let safe = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &files).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                all_1.push(
                    world
                        .call(&p, "replace", Args::new([text("'"), text("'\\''")]))
                        .await?,
                );
            }
            all_1
        });
        let prelude = list({
            let mut all_4 = Vec::new();
            all_4.push(text("set +e"));
            all_4.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(world, &safe).await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let p = thing_7;
                                    all_5.push({
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("[ -r '");
                                        shown_8 += &shown(world, &p, ' ', "").await?;
                                        shown_8.push_str("' ] && . '");
                                        shown_8 += &shown(world, &p, ' ', "").await?;
                                        shown_8.push_str("' 2>/dev/null || true");
                                        Val::from(shown_8)
                                    });
                                }
                                all_5
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_4
        });
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .call(&text("\n"), "join", Args::new([prelude.clone()]))
                    .await?,
                &text("\n"),
            )
            .await?,
            &cmd_string,
        )
        .await
    })
}

/// `terminal_backends.local:_append_dropped_path_entries`
fn append_dropped_path_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_string = locals.take("cmd_string");
        let parent_path = locals.take("parent_path");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            return Ok(cmd_string.clone());
        }
        let entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([world
                            .call(&parent_path, "split", Args::new([text(":")]))
                            .await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let d = thing_3;
                if !(world.is_true(&d).await?
                    && (!(world
                        .is_true(&call(world, "posixpath:isabs", Args::new([d.clone()])).await?)
                        .await?)
                        || world
                            .is_true(&call(world, "posixpath:isdir", Args::new([d.clone()])).await?)
                            .await?))
                {
                    continue;
                }
                all_1.push(d.clone());
            }
            all_1
        });
        if !world.is_true(&entries).await? {
            return Ok(cmd_string.clone());
        }
        let restore = {
            let mut shown_4 = String::new();
            shown_4.push_str("for __hermes_p in ");
            shown_4 += &shown(
                world,
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(world, &entries).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let d = thing_7;
                                all_5.push(
                                    call(world, "shlex:quote", Args::new([d.clone()])).await?,
                                );
                            }
                            all_5
                        })]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str("; do case \":$PATH:\" in *\":$__hermes_p:\"*) ;; *) PATH=\"${PATH:+$PATH:}$__hermes_p\" ;; esac; done; unset __hermes_p; export PATH");
            Val::from(shown_4)
        };
        op(
            world,
            Op::Add,
            &op(world, Op::Add, &restore, &text("\n")).await?,
            &cmd_string,
        )
        .await
    })
}

/// `terminal_backends.local:_group_is_alive`
fn group_is_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let pgid = locals.take("pgid");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.call(&proc, "poll", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            call(world, "os:killpg", Args::new([pgid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ProcessLookupError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:PermissionError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `terminal_backends.local:_wait_for_group_exit`
fn wait_for_group_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let pgid = locals.take("pgid");
        let timeout = locals.take("timeout");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        loop {
            if !(world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.local:_group_is_alive",
                        Args::new([proc.clone(), pgid.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
        }
    })
}

/// `terminal_backends.local:_stop_foreground_scope_unit`
fn stop_foreground_scope_unit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let unit = call(
            world,
            "builtins:getattr",
            Args::new([proc.clone(), text("_hermes_scope_unit"), Val::None]),
        )
        .await?;
        if world.is_true(&unit).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("terminal_backends.local:systemd_scope")
                                .await?,
                            "_stop_systemd_unit",
                            Args::new([unit.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            world.call(&world.look_up("terminal_backends.local:logger").await?, "debug", Args::new([text("foreground scope %s could not be reaped; the unit may outlive the command (its cgroup still holds survivors)"), unit.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_PendingPosixGroupKill.finish_batch`
fn pending_posix_group_kill_finish_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        call(
            world,
            "terminal_backends.local:_finish_posix_group_kills",
            Args::new([items.clone()]).with("stop_scopes", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_snapshot_descendants`
fn snapshot_descendants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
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
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&psutil, "Process", Args::new([pid.clone()]))
                            .await?,
                        "children",
                        Args::default().with("recursive", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("terminal_backends.local:logger").await?,
                            "debug",
                            Args::new([
                                text("psutil descendant snapshot failed for pid %s"),
                                pid.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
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
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_start_posix_group_term`
fn start_posix_group_term(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let expected_start = call(
            world,
            "builtins:getattr",
            Args::new([proc.clone(), text("_hermes_pgid_start"), Val::None]),
        )
        .await?;
        let mut pgid = Val::None;
        let mut done_1 = block(async {
            pgid = call(
                world,
                "os:getpgid",
                Args::new([world.get(&proc, "pid").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ProcessLookupError")?).await? {
                done_1 = block(async {
                    if {
                        pgid = call(
                            world,
                            "builtins:getattr",
                            Args::new([proc.clone(), text("_hermes_pgid"), Val::None]),
                        )
                        .await?;
                        pgid.clone()
                    }
                    .is_none()
                    {
                        return Err(error_2.clone());
                    }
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
        let descendants = call(
            world,
            "terminal_backends.local:_snapshot_descendants",
            Args::new([world.get(&proc, "pid").await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "terminal_backends.local:_leader_is_ours",
                    Args::new([pgid.clone(), expected_start.clone()]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "terminal_backends.local:_sweep_escaped_descendants",
                Args::new([descendants.clone(), pgid.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if equal(
            world,
            &pgid,
            &call(world, "os:getpgrp", Args::default()).await?,
        )
        .await?
        {
            call(
                world,
                "terminal_backends.local:_kill_known_pids",
                Args::new([proc.clone(), descendants.clone()]),
            )
            .await?;
            call(
                world,
                "terminal_backends.local:_sweep_escaped_descendants",
                Args::new([descendants.clone(), pgid.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            call(
                world,
                "os:killpg",
                Args::new([pgid.clone(), world.look_up("signal:SIGTERM").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ProcessLookupError")?).await? {
                done_3 = block(async {
                    call(
                        world,
                        "terminal_backends.local:_sweep_escaped_descendants",
                        Args::new([descendants.clone(), pgid.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:PermissionError")?).await? {
                done_3 = block(async {
                    call(
                        world,
                        "terminal_backends.local:_kill_known_pids",
                        Args::new([proc.clone(), descendants.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "terminal_backends.local:_sweep_escaped_descendants",
                        Args::new([descendants.clone(), pgid.clone()]),
                    )
                    .await?;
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
        call(
            world,
            "terminal_backends.local:_PendingPosixGroupKill",
            Args::new([
                proc.clone(),
                pgid.clone(),
                expected_start.clone(),
                descendants.clone(),
                call(world, "time:monotonic", Args::default()).await?,
            ]),
        )
        .await
    })
}

/// `terminal_backends.local:_complete_posix_group_item`
fn complete_posix_group_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let sweep = locals.take("sweep");
        let stop_scopes = locals.take("stop_scopes");
        if world.is_true(&sweep).await? {
            call(
                world,
                "terminal_backends.local:_sweep_escaped_descendants",
                Args::new([
                    world.get(&item_, "descendants").await?,
                    world.get(&item_, "pgid").await?,
                ]),
            )
            .await?;
        }
        if world.is_true(&stop_scopes).await? {
            call(
                world,
                "terminal_backends.local:_stop_foreground_scope_unit",
                Args::new([world.get(&item_, "proc").await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_sleep_until_earliest`
fn sleep_until_earliest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let earliest_due = locals.take("earliest_due");
        if earliest_due.is_none() {
            return Ok(Val::None);
        }
        let sleep_s = call(
            world,
            "builtins:min",
            Args::new([
                Val::Float(0.05),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        op(
                            world,
                            Op::Sub,
                            &earliest_due,
                            &call(world, "time:monotonic", Args::default()).await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        if ordered(world, &sleep_s, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            call(world, "time:sleep", Args::new([sleep_s.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_escalate_posix_group`
fn escalate_posix_group(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let stop_scopes = locals.take("stop_scopes");
        if !(world
            .is_true(
                &call(
                    world,
                    "terminal_backends.local:_leader_is_ours",
                    Args::new([
                        world.get(&item_, "pgid").await?,
                        world.get(&item_, "expected_start").await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "terminal_backends.local:_complete_posix_group_item",
                Args::new([item_.clone()])
                    .with("sweep", Val::Bool(false))
                    .with("stop_scopes", stop_scopes.clone()),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "os:killpg",
                Args::new([
                    world.get(&item_, "pgid").await?,
                    world.look_up("signal:SIGKILL").await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ProcessLookupError")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "terminal_backends.local:_complete_posix_group_item",
                        Args::new([item_.clone()])
                            .with("sweep", Val::Bool(true))
                            .with("stop_scopes", stop_scopes.clone()),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "terminal_backends.local:_kill_known_pids",
                        Args::new([
                            world.get(&item_, "proc").await?,
                            world.get(&item_, "descendants").await?,
                        ]),
                    )
                    .await?;
                    call(
                        world,
                        "terminal_backends.local:_complete_posix_group_item",
                        Args::new([item_.clone()])
                            .with("sweep", Val::Bool(true))
                            .with("stop_scopes", stop_scopes.clone()),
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
        Ok(Val::tuple([
            item_.clone(),
            call(world, "time:monotonic", Args::default()).await?,
        ]))
    })
}

/// `terminal_backends.local:_finish_posix_group_kills`
fn finish_posix_group_kills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let term_grace_s = locals.take("term_grace_s");
        let kill_wait_s = locals.take("kill_wait_s");
        let stop_scopes = locals.take("stop_scopes");
        let mut waiting = call(world, "builtins:list", Args::new([items.clone()])).await?;
        let mut escalated = list(vec![]);
        let mut now = Val::None;
        let mut earliest_due = Val::None;
        let mut item_ = Val::None;
        let mut due = Val::None;
        let mut esc = Val::None;
        while world.is_true(&waiting).await? {
            now = call(world, "time:monotonic", Args::default()).await?;
            let still_waiting = list(vec![]);
            earliest_due = Val::None;
            let mut each_1 = Each::of(world, &waiting).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                item_ = thing_2;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_group_is_alive",
                            Args::new([
                                world.get(&item_, "proc").await?,
                                world.get(&item_, "pgid").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    call(
                        world,
                        "terminal_backends.local:_complete_posix_group_item",
                        Args::new([item_.clone()])
                            .with("sweep", Val::Bool(true))
                            .with("stop_scopes", stop_scopes.clone()),
                    )
                    .await?;
                    continue;
                }
                due = op(
                    world,
                    Op::Add,
                    &world.get(&item_, "term_sent_at").await?,
                    &term_grace_s,
                )
                .await?;
                if ordered(world, &now, &due, std::cmp::Ordering::is_ge).await? {
                    if !{
                        esc = call(
                            world,
                            "terminal_backends.local:_escalate_posix_group",
                            Args::new([item_.clone()]).with("stop_scopes", stop_scopes.clone()),
                        )
                        .await?;
                        esc.clone()
                    }
                    .is_none()
                    {
                        world
                            .call(&escalated, "append", Args::new([esc.clone()]))
                            .await?;
                    }
                } else {
                    world
                        .call(&still_waiting, "append", Args::new([item_.clone()]))
                        .await?;
                    earliest_due = if earliest_due.is_none() {
                        due.clone()
                    } else {
                        call(
                            world,
                            "builtins:min",
                            Args::new([earliest_due.clone(), due.clone()]),
                        )
                        .await?
                    };
                }
            }
            waiting = still_waiting.clone();
            if world.is_true(&waiting).await? {
                call(
                    world,
                    "terminal_backends.local:_sleep_until_earliest",
                    Args::new([earliest_due.clone()]),
                )
                .await?;
            }
        }
        let mut kill_sent_at = Val::None;
        while world.is_true(&escalated).await? {
            now = call(world, "time:monotonic", Args::default()).await?;
            let still_escalated = list(vec![]);
            earliest_due = Val::None;
            let mut each_3 = Each::of(world, &escalated).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                item_ = part_5;
                kill_sent_at = part_6;
                due = op(world, Op::Add, &kill_sent_at, &kill_wait_s).await?;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_group_is_alive",
                            Args::new([
                                world.get(&item_, "proc").await?,
                                world.get(&item_, "pgid").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                    || (ordered(world, &now, &due, std::cmp::Ordering::is_ge).await?)
                {
                    let scope_7 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([
                            world.look_up("subprocess:TimeoutExpired").await?,
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?;
                    enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        world
                            .call(
                                &world.get(&item_, "proc").await?,
                                "wait",
                                Args::default().with("timeout", Val::Float(0.2)),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_7, done_8).await? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    call(
                        world,
                        "terminal_backends.local:_complete_posix_group_item",
                        Args::new([item_.clone()])
                            .with("sweep", Val::Bool(true))
                            .with("stop_scopes", stop_scopes.clone()),
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &still_escalated,
                            "append",
                            Args::new([Val::tuple([item_.clone(), kill_sent_at.clone()])]),
                        )
                        .await?;
                    earliest_due = if earliest_due.is_none() {
                        due.clone()
                    } else {
                        call(
                            world,
                            "builtins:min",
                            Args::new([earliest_due.clone(), due.clone()]),
                        )
                        .await?
                    };
                }
            }
            escalated = still_escalated.clone();
            if world.is_true(&escalated).await? {
                call(
                    world,
                    "terminal_backends.local:_sleep_until_earliest",
                    Args::new([earliest_due.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_sweep_escaped_descendants`
fn sweep_escaped_descendants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let descendants = locals.take("descendants");
        let pgid = locals.take("pgid");
        let mut each_1 = Each::of(world, &descendants).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let child = thing_2;
            let mut done_3 = block(async {
                if !(world
                    .is_true(&world.call(&child, "is_running", Args::default()).await?)
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                let mut done_4 = block(async {
                    if equal(
                        world,
                        &call(
                            world,
                            "os:getpgid",
                            Args::new([world.get(&child, "pid").await?]),
                        )
                        .await?,
                        &pgid,
                    )
                    .await?
                    {
                        return Ok(Flow::Continue);
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                        done_4 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                world.call(&child, "kill", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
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
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_leader_is_ours`
fn leader_is_ours(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pgid = locals.take("pgid");
        let expected_start = locals.take("expected_start");
        if pgid.is_none() {
            return Ok(Val::Bool(false));
        }
        if expected_start.is_none() {
            return Ok(Val::Bool(true));
        }
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let start_time_fingerprints_match = world
            .look_up("gateway.status:start_time_fingerprints_match")
            .await?;
        let mut current = Val::None;
        let mut done_1 = block(async {
            current = world
                .call(
                    &get_process_start_time,
                    "__call__",
                    Args::new([pgid.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if current.is_none() {
            return Ok(Val::Bool(true));
        }
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &start_time_fingerprints_match,
                        "__call__",
                        Args::new([expected_start.clone(), current.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_kill_process_group_posix`
fn kill_process_group_posix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let pending = call(
            world,
            "terminal_backends.local:_start_posix_group_term",
            Args::new([proc.clone()]),
        )
        .await?;
        if !pending.is_none() {
            call(
                world,
                "terminal_backends.local:_finish_posix_group_kills",
                Args::new([list(vec![pending.clone()])]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_kill_known_pids`
fn kill_known_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let descendants = locals.take("descendants");
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(proc.clone());
                all_3.extend(world.items(&descendants).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let target = thing_2;
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                world.call(&target, "kill", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_kill_process_windows`
fn kill_process_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let mut done_1 = block(async {
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            let terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
            world
                .call(
                    &terminate_pid,
                    "__call__",
                    Args::new([world.get(&proc, "pid").await?])
                        .with("force", Val::Bool(true))
                        .with(
                            "expected_start_time",
                            world
                                .call(
                                    &get_process_start_time,
                                    "__call__",
                                    Args::new([world.get(&proc, "pid").await?]),
                                )
                                .await?,
                        ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world.call(&proc, "kill", Args::default()).await?;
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
        let scope_3 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.look_up("subprocess:TimeoutExpired").await?,
                world.name("builtins:OSError")?,
            ]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world
                .call(
                    &proc,
                    "wait",
                    Args::default().with("timeout", Val::Float(2.0)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_warn_foreground_scope_degraded`
fn warn_foreground_scope_degraded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let detail = locals.take("detail");
        if world
            .is_true(
                &world
                    .look_up("terminal_backends.local:_foreground_degraded_warned")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        put_global(
            world,
            "terminal_backends.local",
            "_foreground_degraded_warned",
            Val::Bool(true),
        )
        .await?;
        world
            .call(
                &world.look_up("terminal_backends.local:logger").await?,
                "warning",
                Args::new([
                    text("%s; %s"),
                    detail.clone(),
                    world
                        .look_up("terminal_backends.local:_FOREGROUND_DEGRADED_CONSEQUENCE")
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.local:_foreground_scope_argv`
fn foreground_scope_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let run_env = locals.take("run_env");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        if !(world
            .is_true(
                &world
                    .get(
                        &world
                            .look_up("terminal_backends.local:systemd_scope")
                            .await?,
                        "_IS_LINUX",
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(&call(world, "os:environ.get", Args::new([text("INVOCATION_ID")])).await?)
                .await?)
        {
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("terminal_backends.local:systemd_scope")
                            .await?,
                        "_is_supervised_gateway_process",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("terminal_backends.local:systemd_scope")
                            .await?,
                        "_systemd_run_user_scope_available",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "terminal_backends.local:_warn_foreground_scope_degraded",
                Args::new([text("systemd-run --user --scope is unavailable")]),
            )
            .await?;
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        let probe_env = call(world, "builtins:dict", Args::new([run_env.clone()])).await?;
        world
            .call(
                &probe_env,
                "pop",
                Args::new([text("DBUS_SESSION_BUS_ADDRESS"), Val::None]),
            )
            .await?;
        let bus_env = world
            .call(
                &world
                    .look_up("terminal_backends.local:systemd_scope")
                    .await?,
                "systemd_user_bus_env",
                Args::new([probe_env.clone()]),
            )
            .await?;
        if !contains(world, &bus_env, &text("DBUS_SESSION_BUS_ADDRESS")).await? {
            call(
                world,
                "terminal_backends.local:_warn_foreground_scope_degraded",
                Args::new([text("user D-Bus session is gone")]),
            )
            .await?;
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        let own_bus = world
            .call(
                &run_env,
                "get",
                Args::new([text("DBUS_SESSION_BUS_ADDRESS")]),
            )
            .await?;
        let mut inner = args_.clone();
        if world.is_true(&own_bus).await?
            && (!equal(
                world,
                &own_bus,
                &item(world, &bus_env, &text("DBUS_SESSION_BUS_ADDRESS")).await?,
            )
            .await?)
        {
            inner = list({
                let mut all_1 = Vec::new();
                all_1.push(text("env"));
                all_1.push({
                    let mut shown_2 = String::new();
                    shown_2.push_str("DBUS_SESSION_BUS_ADDRESS=");
                    shown_2 += &shown(world, &own_bus, ' ', "").await?;
                    Val::from(shown_2)
                });
                all_1.extend(world.items(&args_).await?);
                all_1
            });
        }
        let suffix = {
            let mut shown_3 = String::new();
            shown_3 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("-");
            shown_3 += &shown(
                world,
                &item(
                    world,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                    &slice(world, Val::None, Val::Int(8), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        let scoped = world
            .call(
                &world
                    .look_up("terminal_backends.local:systemd_scope")
                    .await?,
                "_build_systemd_scope_argv",
                Args::new([inner.clone()])
                    .with("unit_suffix", suffix.clone())
                    .with(
                        "prefix",
                        world
                            .look_up("terminal_backends.local:_FOREGROUND_SCOPE_PREFIX")
                            .await?,
                    )
                    .with("memory_max", Val::Bool(false)),
            )
            .await?;
        if equal(world, &scoped, &inner).await? {
            call(
                world,
                "terminal_backends.local:_warn_foreground_scope_degraded",
                Args::new([text("no systemd-run wrapper could be built")]),
            )
            .await?;
            return Ok(Val::tuple([args_.clone(), Val::None, run_env.clone()]));
        }
        put_global(
            world,
            "terminal_backends.local",
            "_foreground_scope_issued",
            Val::Bool(true),
        )
        .await?;
        Ok(Val::tuple([
            scoped.clone(),
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(
                    world,
                    &world
                        .look_up("terminal_backends.local:_FOREGROUND_SCOPE_PREFIX")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("-");
                shown_4 += &shown(world, &suffix, ' ', "").await?;
                shown_4.push_str(".scope");
                Val::from(shown_4)
            },
            bus_env.clone(),
        ]))
    })
}

/// `terminal_backends.local:foreground_scope_pid`
fn foreground_scope_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let unit_name = locals.take("unit_name");
        let prefix = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("terminal_backends.local:_FOREGROUND_SCOPE_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("-");
            Val::from(shown_1)
        };
        if !(world
            .is_true(
                &world
                    .call(&unit_name, "startswith", Args::new([prefix.clone()]))
                    .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&unit_name, "endswith", Args::new([text(".scope")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let head = item(
            world,
            &world
                .call(
                    &item(
                        world,
                        &unit_name,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            negative(
                                world,
                                &call(world, "builtins:len", Args::new([text(".scope")])).await?,
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    "split",
                    Args::new([text("-"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok(
            if world
                .is_true(&world.call(&head, "isdigit", Args::default()).await?)
                .await?
            {
                call(world, "builtins:int", Args::new([head.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `terminal_backends.local:sweep_dead_foreground_scopes`
fn sweep_dead_foreground_scopes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut swept = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("terminal_backends.local:systemd_scope")
                        .await?,
                    "list_systemd_user_scope_units",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(
                            world,
                            &world
                                .look_up("terminal_backends.local:_FOREGROUND_SCOPE_PREFIX")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str("-*.scope");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let unit = thing_2;
            let pid = call(
                world,
                "terminal_backends.local:foreground_scope_pid",
                Args::new([unit.clone()]),
            )
            .await?;
            if pid.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_pid_exists",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("terminal_backends.local:systemd_scope")
                                .await?,
                            "_stop_systemd_unit",
                            Args::new([unit.clone()]).with("no_block", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?
            {
                swept = change(world, Op::Add, &swept, &Val::Int(1)).await?;
            }
        }
        Ok(swept.clone())
    })
}

/// `terminal_backends.local:stop_foreground_scopes`
fn stop_foreground_scopes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("terminal_backends.local:_foreground_scope_issued")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .look_up("terminal_backends.local:systemd_scope")
                    .await?,
                "_stop_systemd_unit",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("terminal_backends.local:_FOREGROUND_SCOPE_PREFIX")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("-");
                    shown_1 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("-*.scope");
                    Val::from(shown_1)
                }])
                .with("no_block", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment._additional_profile_scoped_passthrough_names`
fn local_environment_additional_profile_scoped_passthrough_names(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let merged = call(
            world,
            "builtins:dict",
            Args::new([op(
                world,
                Op::Or,
                &world.look_up("os:environ").await?,
                &world.get(&this, "env").await?,
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:tuple", Args::new([call(world, "builtins:sorted", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &merged).await?;
while let Some(thing_3) = each_2.next(world).await? {
let name = thing_3;
if !(world.is_instance(&name, &world.name("builtins:str")?).await? && world.is_true(&call(world, "terminal_backends.local:_matches_terminal_first_party_prefix", Args::new([name.clone()])).await?).await?) { continue; }
all_1.push(name.clone());
}
all_1 })])).await?])).await
    })
}

/// `terminal_backends.local:LocalEnvironment._snapshot_excluded_passthrough_names`
fn local_environment_snapshot_excluded_passthrough_names(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_env_names = world
            .look_up("hermes_cli.plugins_session_env:session_env_names")
            .await?;
        let registered = op(
            world,
            Op::Or,
            &call(
                world,
                "terminal_backends.local:_home_declared_key_env",
                Args::default(),
            )
            .await?,
            &call(
                world,
                "terminal_backends.local:_bootstrap_token_env_now",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let folded = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(
                    world,
                    "terminal_backends.local:_plugin_terminal_env_strip_folded",
                    Args::default(),
                )
                .await?,
                &registered,
            )
            .await?,
            &call(
                world,
                "terminal_backends.local:plugin_secret_env",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let live = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&this, "_captured_env_names", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let n = thing_3;
                if !((contains(
                    world,
                    &folded,
                    &world.call(&n, "upper", Args::default()).await?,
                )
                .await?)
                    || (contains(
                        world,
                        &registered,
                        &world
                            .call(
                                &world
                                    .look_up("terminal_backends.local:_NUMBERED_SIBLING_RE")
                                    .await?,
                                "sub",
                                Args::new([
                                    text(""),
                                    world.call(&n, "upper", Args::default()).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(n.clone());
            }
            all_1
        })
        .await?;
        let declared = world
            .iterator(&list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &op(world, Op::Or, &folded, &live).await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let n = thing_6;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("terminal_backends.local:_SHELL_ENV_NAME_RE")
                                        .await?,
                                    "fullmatch",
                                    Args::new([n.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(n.clone());
                }
                all_4
            }))
            .await?;
        call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_7 = Vec::new();
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:super",
                                            Args::new([
                                                world.class_value(
                                                    "terminal_backends.local:LocalEnvironment",
                                                ),
                                                this.clone(),
                                            ]),
                                        )
                                        .await?,
                                        "_snapshot_excluded_passthrough_names",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .call(&session_env_names, "__call__", Args::default())
                                    .await?,
                            )
                            .await?,
                    );
                    all_7.extend(world.items(&declared).await?);
                    all_7
                })
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `terminal_backends.local:LocalEnvironment._captured_env_names`
fn local_environment_captured_env_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut names = set(world, {
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&world.look_up("os:environ").await?).await?);
            all_1.extend(
                world
                    .items(&{
                        let first_2 = call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), text("env"), Val::None]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    })
                    .await?,
            );
            all_1
        })
        .await?;
        let mut handoff = Val::None;
        if !{
            handoff = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_secret_handoff"), Val::None]),
            )
            .await?;
            handoff.clone()
        }
        .is_none()
        {
            names = change(
                world,
                Op::Or,
                &names,
                &world.call(&handoff, "names", Args::default()).await?,
            )
            .await?;
        }
        let mut snapshot = Val::None;
        let mut each_3 = Each::of(
            world,
            &if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_snapshot_path"), Val::None]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(&this, "_shell_state_paths", Args::default())
                    .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let path = thing_4;
            let mut done_5 = block(async {
let scope_6 = call(world, "builtins:open", Args::new([path.clone(), text("rb")])).await?;
let entered_8 = enter(world, &scope_6).await?;
let done_7 = block(async {
snapshot = entered_8;
world.call(&names, "update", Args::new([list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &world.call(&world.look_up("terminal_backends.local:_SNAPSHOT_EXPORT_NAME_RE").await?, "findall", Args::new([world.call(&snapshot, "read", Args::default()).await?])).await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let m = thing_11;
all_9.push(world.call(&m, "decode", Args::new([text("ascii")])).await?);
}
all_9 })])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_6, done_7).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
            if let Err(error_12) = &done_5 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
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
        }
        set(world, {
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &names).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let n = thing_15;
                if !(world.is_instance(&n, &world.name("builtins:str")?).await?) {
                    continue;
                }
                all_13.push(n.clone());
            }
            all_13
        })
        .await
    })
}

/// `terminal_backends.local:LocalEnvironment.__init__`
fn local_environment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwd = locals.take("cwd");
        let timeout = locals.take("timeout");
        let env = locals.take("env");
        let persistent = locals.take("persistent");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("terminal_backends.local:LocalEnvironment"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with(
                        "cwd",
                        call(
                            world,
                            "terminal_backends.local:_resolve_local_initial_cwd",
                            Args::new([cwd.clone()]),
                        )
                        .await?,
                    )
                    .with("timeout", timeout.clone())
                    .with("env", env.clone())
                    .with("persist_env", persistent.clone()),
            )
            .await?;
        world
            .set(
                &this,
                "_secret_handoff",
                call(
                    world,
                    "terminal_backends.local:SecretHandoff",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world.call(&this, "init_session", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment._secret_dump_args`
fn local_environment_secret_dump_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
            || (call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_secret_handoff"), Val::None]),
            )
            .await?
            .is_none())
        {
            return Ok(NewDict::default().done());
        }
        let names = Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "terminal_backends.local:profile_secret_names",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.extend(
                world
                    .items(
                        &world
                            .call(
                                &world.get(&this, "_secret_handoff").await?,
                                "names",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1
        });
        Ok({
            let new_2 = NewDict::default();
            new_2.put(
                text("secret_fd"),
                call(
                    world,
                    "terminal_backends.local:_secret_fd_token",
                    Args::new([world.get(&this, "_session_id").await?]),
                )
                .await?,
            );
            new_2.put(text("secret_names"), names.clone());
            new_2.put(
                text("secret_gen"),
                call(
                    world,
                    "terminal_backends.local:_secret_gen_token",
                    Args::new([world.get(&this, "_session_id").await?]),
                )
                .await?,
            );
            new_2.put(
                text("secret_src"),
                call(
                    world,
                    "terminal_backends.local:_secret_src_token",
                    Args::new([world.get(&this, "_session_id").await?]),
                )
                .await?,
            );
            new_2.put(
                text("secret_restore"),
                call(
                    world,
                    "terminal_backends.local:_secret_restore_token",
                    Args::new([world.get(&this, "_session_id").await?]),
                )
                .await?,
            );
            new_2.done()
        })
    })
}

/// `terminal_backends.local:LocalEnvironment.get_temp_dir`
fn local_environment_get_temp_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut candidate = Val::None;
        let mut cache_dir = Val::None;
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &Val::tuple([text("TERMINAL_TEMP_DIR"), text("TMPDIR")]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                candidate = {
                    let first_3 = world
                        .call(
                            &world.get(&this, "env").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(world, "os:environ.get", Args::new([key.clone()])).await?
                    }
                };
                if world.is_true(&candidate).await?
                    && world
                        .is_true(
                            &call(world, "posixpath:isabs", Args::new([candidate.clone()])).await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &call(world, "posixpath:isdir", Args::new([candidate.clone()])).await?,
                        )
                        .await?
                {
                    return world
                        .call(
                            &call(
                                world,
                                "terminal_backends.local:Path",
                                Args::new([candidate.clone()]),
                            )
                            .await?,
                            "as_posix",
                            Args::default(),
                        )
                        .await;
                }
            }
            cache_dir = {
                let first_4 = call(
                    world,
                    "terminal_backends.local:_default_terminal_temp_dir",
                    Args::default(),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "terminal_backends.local:Path",
                            Args::new([call(world, "tempfile:gettempdir", Args::default()).await?]),
                        )
                        .await?,
                        &text("hermes_terminal"),
                    )
                    .await?
                }
            };
            world
                .call(
                    &cache_dir,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "terminal_backends.local:_prune_terminal_temp_once",
                Args::default(),
            )
            .await?;
            return world
                .call(
                    &call(world, "builtins:str", Args::new([cache_dir.clone()])).await?,
                    "replace",
                    Args::new([text("\\"), text("/")]),
                )
                .await;
        }
        let posix = world.closure(
            "terminal_backends.local:LocalEnvironment.get_temp_dir.<locals>._posix",
            &[],
            local_environment_get_temp_dir_posix,
            vec![Param {
                name: "p",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut each_5 = Each::of(
            world,
            &Val::tuple([
                text("TERMINAL_TEMP_DIR"),
                text("TMPDIR"),
                text("TMP"),
                text("TEMP"),
            ]),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let env_var = thing_6;
            candidate = {
                let first_7 = world
                    .call(
                        &world.get(&this, "env").await?,
                        "get",
                        Args::new([env_var.clone()]),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    call(world, "os:environ.get", Args::new([env_var.clone()])).await?
                }
            };
            if world.is_true(&candidate).await?
                && world
                    .is_true(
                        &world
                            .call(&candidate, "startswith", Args::new([text("/")]))
                            .await?,
                    )
                    .await?
                && ((!equal(world, &env_var, &text("TERMINAL_TEMP_DIR")).await?)
                    || world
                        .is_true(
                            &call(world, "posixpath:isdir", Args::new([candidate.clone()])).await?,
                        )
                        .await?)
            {
                return world
                    .call(&posix, "__call__", Args::new([candidate.clone()]))
                    .await;
            }
        }
        let mut done_8 = block(async {
            cache_dir = call(
                world,
                "terminal_backends.local:_default_terminal_temp_dir",
                Args::default(),
            )
            .await?;
            world
                .call(
                    &cache_dir,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            let resolved = call(world, "builtins:str", Args::new([cache_dir.clone()])).await?;
            if world
                .is_true(
                    &world
                        .call(&resolved, "startswith", Args::new([text("/")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "os:access",
                            Args::new([
                                resolved.clone(),
                                op(
                                    world,
                                    Op::Or,
                                    &world.look_up("os:W_OK").await?,
                                    &world.look_up("os:X_OK").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "terminal_backends.local:_prune_terminal_temp_once",
                    Args::default(),
                )
                .await?;
                return Ok(Flow::Return(
                    world
                        .call(&posix, "__call__", Args::new([resolved.clone()]))
                        .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_8 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let fallback = call(world, "tempfile:gettempdir", Args::default()).await?;
        world
            .call(
                &posix,
                "__call__",
                Args::new([
                    if world
                        .is_true(
                            &world
                                .call(&fallback, "startswith", Args::new([text("/")]))
                                .await?,
                        )
                        .await?
                    {
                        fallback.clone()
                    } else {
                        call(world, "posixpath:abspath", Args::new([fallback.clone()])).await?
                    },
                ]),
            )
            .await
    })
}

/// `terminal_backends.local:LocalEnvironment.get_temp_dir.<locals>._posix`
fn local_environment_get_temp_dir_posix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok({
            let first_1 = world.call(&p, "rstrip", Args::new([text("/")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("/")
            }
        })
    })
}

/// `terminal_backends.local:LocalEnvironment._quote_cwd_for_cd`
fn local_environment_quote_cwd_for_cd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        world
            .call(
                &world
                    .look_up("terminal_backends.local:BaseEnvironment")
                    .await?,
                "_quote_cwd_for_cd",
                Args::new([call(
                    world,
                    "terminal_backends.local:_windows_to_msys_path",
                    Args::new([cwd.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `terminal_backends.local:LocalEnvironment._quote_shell_path`
fn local_environment_quote_shell_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "terminal_backends.local:_quote_bash_path",
            Args::new([path.clone()]),
        )
        .await
    })
}

/// `terminal_backends.local:LocalEnvironment._usable_cwd`
fn local_environment_usable_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwd = locals.take("cwd");
        let mut resolved = call(world, "posixpath:expanduser", Args::new([cwd.clone()])).await?;
        if world.is_true(&resolved).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:isabs",
                        Args::new([call(
                            world,
                            "terminal_backends.local:_msys_to_windows_path",
                            Args::new([resolved.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            resolved = call(
                world,
                "posixpath:join",
                Args::new([world.get(&this, "cwd").await?, resolved.clone()]),
            )
            .await?;
        }
        let safe_cwd = call(
            world,
            "terminal_backends.local:_resolve_safe_cwd",
            Args::new([resolved.clone()]),
        )
        .await?;
        if (equal(world, &safe_cwd, &resolved).await?)
            || (equal(
                world,
                &safe_cwd,
                &call(
                    world,
                    "terminal_backends.local:_msys_to_windows_path",
                    Args::new([resolved.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([
                if !equal(world, &resolved, &cwd).await? {
                    cwd.clone()
                } else {
                    safe_cwd.clone()
                },
                Val::None,
            ]));
        }
        Ok(Val::tuple([safe_cwd.clone(), {
            let new_1 = NewDict::default();
            new_1.put(text("requested"), cwd.clone());
            new_1.put(text("used"), safe_cwd.clone());
            new_1.done()
        }]))
    })
}

/// `terminal_backends.local:LocalEnvironment._spawn_cwd`
fn local_environment_spawn_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "terminal_backends.local:_resolve_safe_cwd",
            Args::new([world.get(&this, "cwd").await?]),
        )
        .await
    })
}

/// `terminal_backends.local:LocalEnvironment._launch_prefix`
fn local_environment_launch_prefix(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::tuple([])) })
}

/// `terminal_backends.local:LocalEnvironment._run_bash`
fn local_environment_run_bash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut cmd_string = locals.take("cmd_string");
        let login = locals.take("login");
        let stdin_data = locals.take("stdin_data");
        let bash = call(world, "terminal_backends.local:_find_bash", Args::default()).await?;
        let mut run_env = call(
            world,
            "terminal_backends.local:_make_run_env",
            Args::new([world.get(&this, "env").await?]),
        )
        .await?;
        let handoff = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_secret_handoff"), Val::None]),
        )
        .await?;
        let session_id = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_session_id"), text("")]),
        )
        .await?;
        let token = call(
            world,
            "terminal_backends.local:_secret_fd_token",
            Args::new([session_id.clone()]),
        )
        .await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([Val::Int(-1), Val::Int(-1), Val::Int(-1), Val::None]),
        )
        .await?;
        let mut secret_fd = part_1;
        let mut source_fd = part_2;
        let mut restore_fd = part_3;
        let mut secret_reader = part_4;
        if !handoff.is_none() && (contains(world, &cmd_string, &token).await?) {
            if !world.is_true(&login).await? {
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .call(
                            &handoff,
                            "open_source",
                            Args::new([world
                                .call(&this, "_shell_state_paths", Args::default())
                                .await?])
                            .with(
                                "skip",
                                world
                                    .call(
                                        &this,
                                        "_snapshot_excluded_passthrough_names",
                                        Args::default(),
                                    )
                                    .await?,
                            ),
                        )
                        .await?,
                )
                .await?;
                source_fd = part_5;
                restore_fd = part_6;
                cmd_string = world
                    .call(
                        &world
                            .call(
                                &cmd_string,
                                "replace",
                                Args::new([
                                    call(
                                        world,
                                        "terminal_backends.local:_secret_src_token",
                                        Args::new([session_id.clone()]),
                                    )
                                    .await?,
                                    call(world, "builtins:str", Args::new([source_fd.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        "replace",
                        Args::new([
                            call(
                                world,
                                "terminal_backends.local:_secret_restore_token",
                                Args::new([session_id.clone()]),
                            )
                            .await?,
                            call(world, "builtins:str", Args::new([restore_fd.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
            let generation = world
                .call(&handoff, "new_generation", Args::default())
                .await?;
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(
                        &handoff,
                        "start_reader",
                        Args::new([
                            world
                                .call(&this, "_snapshot_write_path", Args::new([login.clone()]))
                                .await?,
                            generation.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            secret_fd = part_7;
            secret_reader = part_8;
            cmd_string = world
                .call(
                    &world
                        .call(
                            &cmd_string,
                            "replace",
                            Args::new([
                                token.clone(),
                                call(world, "builtins:str", Args::new([secret_fd.clone()])).await?,
                            ]),
                        )
                        .await?,
                    "replace",
                    Args::new([
                        call(
                            world,
                            "terminal_backends.local:_secret_gen_token",
                            Args::new([session_id.clone()]),
                        )
                        .await?,
                        generation.clone(),
                    ]),
                )
                .await?;
        }
        if world.is_true(&login).await? {
            cmd_string = call(
                world,
                "terminal_backends.local:_append_dropped_path_entries",
                Args::new([
                    cmd_string.clone(),
                    world
                        .call(&run_env, "get", Args::new([text("PATH"), text("")]))
                        .await?,
                ]),
            )
            .await?;
            cmd_string = call(
                world,
                "terminal_backends.local:_prepend_shell_init",
                Args::new([
                    cmd_string.clone(),
                    call(
                        world,
                        "terminal_backends.local:_resolve_shell_init_files",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        let mut command_file = Val::None;
        let mut scope_unit = Val::None;
        let mut proc = Val::None;
        let mut done_9 = block(async {
            if world
                .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                .await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([cmd_string.clone()])).await?,
                    &Val::Int(8000),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                let [part_10, part_11] = unpack(
                    world,
                    &call(
                        world,
                        "terminal_backends.local:_stage_bash_command",
                        Args::new([
                            cmd_string.clone(),
                            world.call(&this, "get_temp_dir", Args::default()).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                command_file = part_10;
                cmd_string = part_11;
            }
            let spawn_cwd = world.call(&this, "_spawn_cwd", Args::default()).await?;
            let launch = call(
                world,
                "terminal_backends.local:HostLaunch",
                Args::new([
                    spawn_cwd.clone(),
                    if world.is_true(&login).await? {
                        text("login")
                    } else {
                        text("command")
                    },
                    Val::Bool(
                        ordered(world, &secret_fd, &Val::Int(0), std::cmp::Ordering::is_ge).await?,
                    ),
                ]),
            )
            .await?;
            let args_ = list({
                let mut all_12 = Vec::new();
                all_12.extend(
                    world
                        .items(
                            &world
                                .call(&this, "_launch_prefix", Args::new([launch.clone()]))
                                .await?,
                        )
                        .await?,
                );
                all_12.push(bash.clone());
                all_12.extend(
                    world
                        .items(&if world.is_true(&login).await? {
                            list(vec![text("-l")])
                        } else {
                            list(vec![])
                        })
                        .await?,
                );
                all_12.push(text("-c"));
                all_12.push(cmd_string.clone());
                all_12
            });
            let [part_13, part_14, part_15] = unpack(
                world,
                &call(
                    world,
                    "terminal_backends.local:_foreground_scope_argv",
                    Args::new([args_.clone(), run_env.clone()]),
                )
                .await?,
            )
            .await?;
            let scoped_args = part_13;
            scope_unit = part_14;
            run_env = part_15;
            proc = call(
                world,
                "subprocess:Popen",
                Args::new([scoped_args.clone()])
                    .with("text", Val::Bool(true))
                    .with("env", run_env.clone())
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("stdout", world.look_up("subprocess:PIPE").await?)
                    .with("stderr", world.look_up("subprocess:STDOUT").await?)
                    .with(
                        "stdin",
                        if !stdin_data.is_none() {
                            world.look_up("subprocess:PIPE").await?
                        } else {
                            world.look_up("subprocess:DEVNULL").await?
                        },
                    )
                    .with("start_new_session", Val::Bool(true))
                    .with("cwd", spawn_cwd.clone())
                    .with(
                        "pass_fds",
                        call(
                            world,
                            "builtins:tuple",
                            Args::new([list({
                                let mut all_16 = Vec::new();
                                let mut each_17 = Each::of(
                                    world,
                                    &Val::tuple([
                                        secret_fd.clone(),
                                        source_fd.clone(),
                                        restore_fd.clone(),
                                    ]),
                                )
                                .await?;
                                while let Some(thing_18) = each_17.next(world).await? {
                                    let fd_2 = thing_18;
                                    if !(ordered(
                                        world,
                                        &fd_2,
                                        &Val::Int(0),
                                        std::cmp::Ordering::is_ge,
                                    )
                                    .await?)
                                    {
                                        continue;
                                    }
                                    all_16.push(fd_2.clone());
                                }
                                all_16
                            })]),
                        )
                        .await?,
                    )
                    .with(
                        "creationflags",
                        if world
                            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                            .await?
                        {
                            call(
                                world,
                                "terminal_backends.local:windows_hide_flags",
                                Args::default(),
                            )
                            .await?
                        } else {
                            Val::Int(0)
                        },
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_9 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:BaseException")?).await? {
                done_9 = block(async {
                    if !command_file.is_none() {
                        let scope_20 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.name("builtins:OSError")?]),
                        )
                        .await?;
                        enter(world, &scope_20).await?;
                        let done_21 = block(async {
                            call(world, "os:unlink", Args::new([command_file.clone()])).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_20, done_21).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                    }
                    return Err(error_19.clone());
                })
                .await;
            }
        }
        let end_22 = block(async {
            let mut each_23 = Each::of(
                world,
                &Val::tuple([secret_fd.clone(), source_fd.clone(), restore_fd.clone()]),
            )
            .await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let fd = thing_24;
                if ordered(world, &fd, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_22 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .set(&proc, "_hermes_command_file", command_file.clone())
            .await?;
        world
            .set(&proc, "_hermes_secret_reader", secret_reader.clone())
            .await?;
        if !(world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?)
        {
            call(
                world,
                "terminal_backends.local:own_process_groups",
                Args::new([list(vec![world.get(&proc, "pid").await?])]),
            )
            .await?;
            let value_25 = world.get(&proc, "pid").await?;
            world
                .set(&proc, "_hermes_owned_pgid", value_25.clone())
                .await?;
            world.set(&proc, "_hermes_pgid", value_25.clone()).await?;
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            world
                .set(
                    &proc,
                    "_hermes_pgid_start",
                    world
                        .call(
                            &get_process_start_time,
                            "__call__",
                            Args::new([world.get(&proc, "pid").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if world.is_true(&scope_unit).await? {
            world
                .set(&proc, "_hermes_scope_unit", scope_unit.clone())
                .await?;
        }
        if !stdin_data.is_none() {
            call(
                world,
                "terminal_backends.local:_pipe_stdin",
                Args::new([proc.clone(), stdin_data.clone()]),
            )
            .await?;
        }
        Ok(proc.clone())
    })
}

/// `terminal_backends.local:LocalEnvironment._wait_for_process`
fn local_environment_wait_for_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let proc = locals.take("proc");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:super",
                            Args::new([
                                world.class_value("terminal_backends.local:LocalEnvironment"),
                                this.clone(),
                            ]),
                        )
                        .await?,
                        "_wait_for_process",
                        Args::new([proc.clone()])
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            let command_file = call(
                world,
                "builtins:getattr",
                Args::new([proc.clone(), text("_hermes_command_file"), Val::None]),
            )
            .await?;
            if !command_file.is_none()
                && (!world.call(&proc, "poll", Args::default()).await?.is_none())
            {
                let scope_3 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    call(world, "os:unlink", Args::new([command_file.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            let mut reader = Val::None;
            if !{
                reader = call(
                    world,
                    "builtins:getattr",
                    Args::new([proc.clone(), text("_hermes_secret_reader"), Val::None]),
                )
                .await?;
                reader.clone()
            }
            .is_none()
            {
                world
                    .call(
                        &reader,
                        "join",
                        Args::default().with("timeout", Val::Int(2)),
                    )
                    .await?;
            }
            let mut owned_pgid = Val::None;
            if !{
                owned_pgid = call(
                    world,
                    "builtins:getattr",
                    Args::new([proc.clone(), text("_hermes_owned_pgid"), Val::None]),
                )
                .await?;
                owned_pgid.clone()
            }
            .is_none()
            {
                world.set(&proc, "_hermes_owned_pgid", Val::None).await?;
                call(
                    world,
                    "terminal_backends.local:release_process_groups",
                    Args::new([list(vec![owned_pgid.clone()])]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment._spawn_long_lived`
fn local_environment_spawn_long_lived(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let argv = locals.take("argv");
        let child_env = locals.take("child_env");
        let spawn_owned = world
            .look_up("hermes_cli.process_identity:spawn_owned")
            .await?;
        let cwd = world.get(&this, "cwd").await?;
        let prefix = world
            .call(
                &this,
                "_launch_prefix",
                Args::new([call(
                    world,
                    "terminal_backends.local:HostLaunch",
                    Args::new([cwd.clone(), text("service"), Val::Bool(false)]),
                )
                .await?]),
            )
            .await?;
        let proc = world
            .call(
                &spawn_owned,
                "__call__",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    all_1.extend(world.items(&prefix).await?);
                    all_1.extend(world.items(&argv).await?);
                    all_1
                })])
                .with("purpose", text("long-lived environment process"))
                .with(
                    "env",
                    call(
                        world,
                        "terminal_backends.local:_make_run_env",
                        Args::new([{
                            let new_2 = NewDict::default();
                            new_2.all(&world.get(&this, "env").await?, world).await?;
                            new_2
                                .all(
                                    &{
                                        let first_3 = child_env.clone();
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    world,
                                )
                                .await?;
                            new_2.done()
                        }]),
                    )
                    .await?,
                )
                .with("cwd", cwd.clone())
                .with("stdin", world.look_up("subprocess:PIPE").await?)
                .with("stdout", world.look_up("subprocess:PIPE").await?)
                .with("stderr", world.look_up("subprocess:DEVNULL").await?)
                .all_named(
                    &if world
                        .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                        .await?
                    {
                        {
                            let new_4 = NewDict::default();
                            new_4.put(
                                text("creationflags"),
                                call(
                                    world,
                                    "terminal_backends.local:windows_hide_flags",
                                    Args::default(),
                                )
                                .await?,
                            );
                            new_4.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?,
            )
            .await?;
        if !(world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?)
        {
            let value_5 = world.get(&proc, "pid").await?;
            world.set(&proc, "_hermes_pgid", value_5.clone()).await?;
            world
                .set(&proc, "_hermes_owned_pgid", value_5.clone())
                .await?;
        }
        Ok(proc.clone())
    })
}

/// `terminal_backends.local:LocalEnvironment._start_graceful_kill`
fn local_environment_start_graceful_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let proc = locals.take("proc");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
            || (!is_same(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "_kill_process").await?,
                        text("__func__"),
                        Val::None,
                    ]),
                )
                .await?,
                &world
                    .get(
                        &world
                            .look_up("terminal_backends.local:LocalEnvironment")
                            .await?,
                        "_kill_process",
                    )
                    .await?,
            ))
        {
            world
                .call(&this, "_kill_process", Args::new([proc.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let mut pending = Val::None;
        let mut done_1 = block(async {
            pending = call(
                world,
                "terminal_backends.local:_start_posix_group_term",
                Args::new([proc.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let scope_3 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_3).await?;
                    let done_4 = block(async {
                        world.call(&proc, "kill", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_3, done_4).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    call(
                        world,
                        "terminal_backends.local:_stop_foreground_scope_unit",
                        Args::new([proc.clone()]),
                    )
                    .await?;
                    if !(world
                        .is_instance(&exc, &world.name("builtins:OSError")?)
                        .await?)
                    {
                        return Err(error_2.clone());
                    }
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
        if pending.is_none() {
            call(
                world,
                "terminal_backends.local:_stop_foreground_scope_unit",
                Args::new([proc.clone()]),
            )
            .await?;
        }
        Ok(pending.clone())
    })
}

/// `terminal_backends.local:LocalEnvironment._kill_process`
fn local_environment_kill_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let mut done_1 = block(async {
            world
                .call(
                    &if world
                        .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
                        .await?
                    {
                        world
                            .look_up("terminal_backends.local:_kill_process_windows")
                            .await?
                    } else {
                        world
                            .look_up("terminal_backends.local:_kill_process_group_posix")
                            .await?
                    },
                    "__call__",
                    Args::new([proc.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let scope_3 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_3).await?;
                    let done_4 = block(async {
                        world.call(&proc, "kill", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_3, done_4).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    if !(world
                        .is_instance(&exc, &world.name("builtins:OSError")?)
                        .await?)
                    {
                        return Err(error_2.clone());
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_5 = block(async {
            call(
                world,
                "terminal_backends.local:_stop_foreground_scope_unit",
                Args::new([proc.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment._force_kill_process`
fn local_environment_force_kill_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let proc = locals.take("proc");
        if world
            .is_true(&world.look_up("terminal_backends.local:_IS_WINDOWS").await?)
            .await?
        {
            return world
                .call(&this, "_kill_process", Args::new([proc.clone()]))
                .await;
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let pgid = {
                let first_3 = call(
                    world,
                    "builtins:getattr",
                    Args::new([proc.clone(), text("_hermes_pgid"), Val::None]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(
                        world,
                        "os:getpgid",
                        Args::new([world.get(&proc, "pid").await?]),
                    )
                    .await?
                }
            };
            if (!equal(
                world,
                &pgid,
                &call(world, "os:getpgrp", Args::default()).await?,
            )
            .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.local:_leader_is_ours",
                            Args::new([
                                pgid.clone(),
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        proc.clone(),
                                        text("_hermes_pgid_start"),
                                        Val::None,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "os:killpg",
                    Args::new([pgid.clone(), world.look_up("signal:SIGKILL").await?]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world.call(&proc, "kill", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let unit = call(
            world,
            "builtins:getattr",
            Args::new([proc.clone(), text("_hermes_scope_unit"), Val::None]),
        )
        .await?;
        let systemctl = if world.is_true(&unit).await? {
            call(world, "shutil:which", Args::new([text("systemctl")])).await?
        } else {
            Val::None
        };
        if world.is_true(&systemctl).await? {
            let scope_6 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                call(
                    world,
                    "subprocess:Popen",
                    Args::new([list(vec![
                        systemctl.clone(),
                        text("--user"),
                        text("--no-block"),
                        text("kill"),
                        text("--signal=SIGKILL"),
                        unit.clone(),
                    ])])
                    .with(
                        "env",
                        world
                            .call(
                                &world
                                    .look_up("terminal_backends.local:systemd_scope")
                                    .await?,
                                "systemd_user_bus_env",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("stdout", world.look_up("subprocess:DEVNULL").await?)
                    .with("stderr", world.look_up("subprocess:DEVNULL").await?),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment._parse_cwd_marker`
fn local_environment_parse_cwd_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = locals.take("result");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("terminal_backends.local:LocalEnvironment"),
                        this.clone(),
                    ]),
                )
                .await?,
                "_parse_cwd_marker",
                Args::new([result.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("cwd_observed")]))
                    .await?,
            )
            .await?
        {
            let normalized = call(
                world,
                "terminal_backends.local:_msys_to_windows_path",
                Args::new([item(world, &result, &text("cwd")).await?]),
            )
            .await?;
            if world.is_true(&normalized).await?
                && world
                    .is_true(
                        &call(world, "posixpath:isdir", Args::new([normalized.clone()])).await?,
                    )
                    .await?
            {
                put_item(world, &result, &text("cwd"), normalized.clone()).await?;
            } else {
                world
                    .call(&result, "pop", Args::new([text("cwd_observed"), Val::None]))
                    .await?;
                world
                    .call(&result, "pop", Args::new([text("cwd"), Val::None]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local:LocalEnvironment.cleanup`
fn local_environment_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "stop_all_processes", Args::default())
            .await?;
        let glob = world.look_up("glob").await?;
        let mut stale = Val::None;
        let mut done_1 = block(async {
            stale = op(
                world,
                Op::Add,
                &world
                    .call(
                        &glob,
                        "glob",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2 +=
                                &shown(world, &world.get(&this, "_snapshot_path").await?, ' ', "")
                                    .await?;
                            shown_2.push_str(".tmp.*");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
                &world
                    .call(
                        &glob,
                        "glob",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 += &shown(
                                world,
                                &item(
                                    world,
                                    &world.get(&this, "_snapshot_path").await?,
                                    &slice(world, Val::None, Val::Int(-3), Val::None).await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str("-*.sh*");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    stale = list(vec![]);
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
        let mut each_5 = Each::of(
            world,
            &Val::tuple({
                let mut all_7 = Vec::new();
                all_7.push(world.get(&this, "_snapshot_path").await?);
                all_7.push(world.get(&this, "_cwd_file").await?);
                all_7.extend(world.items(&stale).await?);
                all_7
            }),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let f = thing_6;
            let scope_8 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                call(world, "os:unlink", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let mut handoff = Val::None;
        if !{
            handoff = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_secret_handoff"), Val::None]),
            )
            .await?;
            handoff.clone()
        }
        .is_none()
        {
            world.call(&handoff, "forget", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.local:_default_terminal_temp_dir",
        default_terminal_temp_dir
    ),
    code!(
        "terminal_backends.local:cleanup_terminal_temp_cache",
        cleanup_terminal_temp_cache
    ),
    code!(
        "terminal_backends.local:_prune_terminal_temp_once",
        prune_terminal_temp_once
    ),
    code!(
        "terminal_backends.local:_msys_to_windows_path",
        msys_to_windows_path
    ),
    code!(
        "terminal_backends.local:msys_drive_to_windows",
        msys_drive_to_windows
    ),
    code!(
        "terminal_backends.local:_resolve_local_initial_cwd",
        resolve_local_initial_cwd
    ),
    code!(
        "terminal_backends.local:_windows_to_msys_path",
        windows_to_msys_path
    ),
    code!("terminal_backends.local:_bash_safe_path", bash_safe_path),
    code!("terminal_backends.local:_quote_bash_path", quote_bash_path),
    code!(
        "terminal_backends.local:_stage_bash_command",
        stage_bash_command
    ),
    code!("terminal_backends.local:_cwd_usable", cwd_usable),
    code!(
        "terminal_backends.local:_resolve_safe_cwd",
        resolve_safe_cwd
    ),
    code!(
        "terminal_backends.local:_apply_profile_home",
        apply_profile_home
    ),
    code!(
        "terminal_backends.local:_inject_session_context_env",
        inject_session_context_env
    ),
    code!(
        "terminal_backends.local:_filter_secret_env",
        filter_secret_env
    ),
    code!(
        "terminal_backends.local:_finalize_child_env",
        finalize_child_env
    ),
    code!("terminal_backends.local:_scrubbed_env", scrubbed_env),
    code!(
        "terminal_backends.local:_sanitize_subprocess_env",
        sanitize_subprocess_env
    ),
    code!("terminal_backends.local:_terminal_env", terminal_env),
    code!(
        "terminal_backends.local:hermes_subprocess_env",
        hermes_subprocess_env
    ),
    code!(
        "terminal_backends.local:_scrub_credentials",
        scrub_credentials
    ),
    code!(
        "terminal_backends.local:build_subprocess_env",
        build_subprocess_env
    ),
    code!(
        "terminal_backends.local:served_profile_child_env",
        served_profile_child_env
    ),
    code!(
        "terminal_backends.local:served_model_cli_env",
        served_model_cli_env
    ),
    code!(
        "terminal_backends.local:drop_deployment_stamps",
        drop_deployment_stamps
    ),
    code!(
        "terminal_backends.local:_profile_child_env",
        profile_child_env
    ),
    code!(
        "terminal_backends.local:keep_deployment_stamps",
        keep_deployment_stamps
    ),
    code!(
        "terminal_backends.local:_carry_bridge_markers",
        carry_bridge_markers
    ),
    code!(
        "terminal_backends.local:_restore_bootstrap_tokens",
        restore_bootstrap_tokens
    ),
    code!(
        "terminal_backends.local:gateway_child_env",
        gateway_child_env
    ),
    code!(
        "terminal_backends.local:keep_launch_login_name",
        keep_launch_login_name
    ),
    code!(
        "terminal_backends.local:host_gateway_child_env",
        host_gateway_child_env
    ),
    code!("terminal_backends.local:_is_routed_home", is_routed_home),
    code!(
        "terminal_backends.local:strip_launch_profile_env",
        strip_launch_profile_env
    ),
    code!(
        "terminal_backends.local:restore_managed_env",
        restore_managed_env
    ),
    code!("terminal_backends.local:_find_bash", find_bash),
    code!(
        "terminal_backends.local:_git_bash_bin_dirs",
        git_bash_bin_dirs
    ),
    code!(
        "terminal_backends.local:_compute_git_bash_bin_dirs",
        compute_git_bash_bin_dirs
    ),
    code!(
        "terminal_backends.local:_prepend_missing_path_entries",
        prepend_missing_path_entries
    ),
    code!(
        "terminal_backends.local:_user_tools_first",
        user_tools_first
    ),
    code!("terminal_backends.local:_find_shell", find_shell),
    code!(
        "terminal_backends.local:_resolve_hermes_bin_dir",
        resolve_hermes_bin_dir
    ),
    code!(
        "terminal_backends.local:_prepend_hermes_bin_dir",
        prepend_hermes_bin_dir
    ),
    code!(
        "terminal_backends.local:_managed_runtime_path_entries",
        managed_runtime_path_entries
    ),
    code!(
        "terminal_backends.local:_user_local_bin_entries",
        user_local_bin_entries
    ),
    code!(
        "terminal_backends.local:_append_missing_sane_path_entries",
        append_missing_sane_path_entries
    ),
    code!(
        "terminal_backends.local:_apply_windows_msys_bash_env_defaults",
        apply_windows_msys_bash_env_defaults
    ),
    code!("terminal_backends.local:_path_env_key", path_env_key),
    code!(
        "terminal_backends.local:routed_terminal_base",
        routed_terminal_base
    ),
    code!("terminal_backends.local:_make_run_env", make_run_env),
    code!(
        "terminal_backends.local:_read_terminal_shell_init_config",
        read_terminal_shell_init_config
    ),
    code!(
        "terminal_backends.local:_resolve_shell_init_files",
        resolve_shell_init_files
    ),
    code!(
        "terminal_backends.local:_prepend_shell_init",
        prepend_shell_init
    ),
    code!(
        "terminal_backends.local:_append_dropped_path_entries",
        append_dropped_path_entries
    ),
    code!("terminal_backends.local:_group_is_alive", group_is_alive),
    code!(
        "terminal_backends.local:_wait_for_group_exit",
        wait_for_group_exit
    ),
    code!(
        "terminal_backends.local:_stop_foreground_scope_unit",
        stop_foreground_scope_unit
    ),
    code!(
        "terminal_backends.local:_PendingPosixGroupKill.finish_batch",
        pending_posix_group_kill_finish_batch
    ),
    code!(
        "terminal_backends.local:_snapshot_descendants",
        snapshot_descendants
    ),
    code!(
        "terminal_backends.local:_start_posix_group_term",
        start_posix_group_term
    ),
    code!(
        "terminal_backends.local:_complete_posix_group_item",
        complete_posix_group_item
    ),
    code!(
        "terminal_backends.local:_sleep_until_earliest",
        sleep_until_earliest
    ),
    code!(
        "terminal_backends.local:_escalate_posix_group",
        escalate_posix_group
    ),
    code!(
        "terminal_backends.local:_finish_posix_group_kills",
        finish_posix_group_kills
    ),
    code!(
        "terminal_backends.local:_sweep_escaped_descendants",
        sweep_escaped_descendants
    ),
    code!("terminal_backends.local:_leader_is_ours", leader_is_ours),
    code!(
        "terminal_backends.local:_kill_process_group_posix",
        kill_process_group_posix
    ),
    code!("terminal_backends.local:_kill_known_pids", kill_known_pids),
    code!(
        "terminal_backends.local:_kill_process_windows",
        kill_process_windows
    ),
    code!(
        "terminal_backends.local:_warn_foreground_scope_degraded",
        warn_foreground_scope_degraded
    ),
    code!(
        "terminal_backends.local:_foreground_scope_argv",
        foreground_scope_argv
    ),
    code!(
        "terminal_backends.local:foreground_scope_pid",
        foreground_scope_pid
    ),
    code!(
        "terminal_backends.local:sweep_dead_foreground_scopes",
        sweep_dead_foreground_scopes
    ),
    code!(
        "terminal_backends.local:stop_foreground_scopes",
        stop_foreground_scopes
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._additional_profile_scoped_passthrough_names",
        local_environment_additional_profile_scoped_passthrough_names
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._snapshot_excluded_passthrough_names",
        local_environment_snapshot_excluded_passthrough_names
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._captured_env_names",
        local_environment_captured_env_names
    ),
    code!(
        "terminal_backends.local:LocalEnvironment.__init__",
        local_environment_init
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._secret_dump_args",
        local_environment_secret_dump_args
    ),
    code!(
        "terminal_backends.local:LocalEnvironment.get_temp_dir",
        local_environment_get_temp_dir
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._quote_cwd_for_cd",
        local_environment_quote_cwd_for_cd
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._quote_shell_path",
        local_environment_quote_shell_path
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._usable_cwd",
        local_environment_usable_cwd
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._spawn_cwd",
        local_environment_spawn_cwd
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._launch_prefix",
        local_environment_launch_prefix
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._run_bash",
        local_environment_run_bash
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._wait_for_process",
        local_environment_wait_for_process
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._spawn_long_lived",
        local_environment_spawn_long_lived
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._start_graceful_kill",
        local_environment_start_graceful_kill
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._kill_process",
        local_environment_kill_process
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._force_kill_process",
        local_environment_force_kill_process
    ),
    code!(
        "terminal_backends.local:LocalEnvironment._parse_cwd_marker",
        local_environment_parse_cwd_marker
    ),
    code!(
        "terminal_backends.local:LocalEnvironment.cleanup",
        local_environment_cleanup
    ),
];
