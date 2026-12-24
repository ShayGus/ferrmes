//! `agent.runtime_self_protection` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.runtime_self_protection:_normalize_path`
fn normalize_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut path = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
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
        if !world.is_true(&path).await? {
            return Ok(text(""));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([path.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &path, &Val::Int(0)).await?,
                &item(world, &path, &Val::Int(-1)).await?,
            )
            .await?)
            && (contains(
                world,
                &text("\"'"),
                &item(world, &path, &Val::Int(0)).await?,
            )
            .await?)
        {
            path = item(
                world,
                &path,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        let mut done_2 = block(async {
            path = call(
                world,
                "posixpath:expandvars",
                Args::new([call(world, "posixpath:expanduser", Args::new([path.clone()])).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    let mut done_4 = block(async {
                        path =
                            call(world, "posixpath:expanduser", Args::new([path.clone()])).await?;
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
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let m = world
                .call(
                    &world
                        .look_up("agent.runtime_self_protection:_WIN_DRIVE_FROM_POSIX_RE")
                        .await?,
                    "match",
                    Args::new([path.clone()]),
                )
                .await?;
            if world.is_true(&m).await? {
                path = {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(
                        world,
                        &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str(":\\");
                    shown_6 += &shown(
                        world,
                        &world.call(&m, "group", Args::new([Val::Int(3)])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                };
            }
            path = world
                .call(&path, "replace", Args::new([text("/"), text("\\")]))
                .await?;
        }
        let sandbox_lexical_path = world
            .look_up("terminal_backends.hosted_scope:sandbox_lexical_path")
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
            return Ok(lexical.clone());
        }
        let mut done_7 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "posixpath:normcase",
                    Args::new([call(
                        world,
                        "posixpath:realpath",
                        Args::new([
                            call(world, "posixpath:normpath", Args::new([path.clone()])).await?
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "posixpath:normcase",
                            Args::new([call(
                                world,
                                "posixpath:normpath",
                                Args::new([path.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:_pyvenv_home`
fn pyvenv_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = world
                .call(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "agent.runtime_self_protection:Path",
                                    Args::new([prefix.clone()]),
                                )
                                .await?,
                                &text("pyvenv.cfg"),
                            )
                            .await?,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8-sig"))
                                .with("errors", text("replace")),
                        )
                        .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut each_3 = Each::of(world, &lines).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            if !contains(world, &line, &text("=")).await? {
                continue;
            }
            let [part_5, part_6] = unpack(
                world,
                &world
                    .call(&line, "split", Args::new([text("="), Val::Int(1)]))
                    .await?,
            )
            .await?;
            let key = part_5;
            let value = part_6;
            if equal(
                world,
                &world
                    .call(
                        &world.call(&key, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("home"),
            )
            .await?
            {
                return world.call(&value, "strip", Args::default()).await;
            }
        }
        Ok(text(""))
    })
}

/// `agent.runtime_self_protection:_protected_snapshot`
fn protected_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let executable = locals.take("executable");
        let prefix = locals.take("prefix");
        let entries = list(vec![]);
        let exe = call(
            world,
            "agent.runtime_self_protection:_normalize_path",
            Args::new([executable.clone()]),
        )
        .await?;
        if world.is_true(&exe).await? {
            world
                .call(
                    &entries,
                    "append",
                    Args::new([Val::tuple([
                        exe.clone(),
                        text("the Python interpreter this Hermes runtime is running from"),
                    ])]),
                )
                .await?;
        }
        let venv = call(
            world,
            "agent.runtime_self_protection:_normalize_path",
            Args::new([prefix.clone()]),
        )
        .await?;
        if world.is_true(&venv).await? && (!equal(world, &venv, &exe).await?) {
            world
                .call(
                    &entries,
                    "append",
                    Args::new([Val::tuple([
                        venv.clone(),
                        text("this Hermes runtime's own virtualenv"),
                    ])]),
                )
                .await?;
        }
        let base_dir = {
            let first_2 = call(
                world,
                "agent.runtime_self_protection:_normalize_path",
                Args::new([call(
                    world,
                    "agent.runtime_self_protection:_pyvenv_home",
                    Args::new([prefix.clone()]),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "agent.runtime_self_protection:_normalize_path",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("sys").await?,
                                text("_base_executable"),
                                text(""),
                            ]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?
            }
        };
        if world.is_true(&base_dir).await? {
            world
                .call(
                    &entries,
                    "append",
                    Args::new([Val::tuple([
                        base_dir.clone(),
                        text("the base interpreter this Hermes venv depends on"),
                    ])]),
                )
                .await?;
            let m = world
                .call(
                    &world
                        .look_up("agent.runtime_self_protection:_UV_INSTALL_DIR_RE")
                        .await?,
                    "match",
                    Args::new([world
                        .call(&base_dir, "replace", Args::new([text("\\"), text("/")]))
                        .await?]),
                )
                .await?;
            if world.is_true(&m).await? {
                let uv_root = call(
                    world,
                    "agent.runtime_self_protection:_normalize_path",
                    Args::new([world.call(&m, "group", Args::new([text("root")])).await?]),
                )
                .await?;
                if world.is_true(&uv_root).await? {
                    world
                        .call(
                            &entries,
                            "append",
                            Args::new([Val::tuple([uv_root.clone(), {
                                let mut shown_3 = String::new();
                                shown_3.push_str(
                                    "the uv-managed Python install this Hermes venv depends on (",
                                );
                                shown_3 += &shown(
                                    world,
                                    &world
                                        .call(&m, "group", Args::new([text("version")]))
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_3.push_str(")");
                                Val::from(shown_3)
                            }])]),
                        )
                        .await?;
                }
            }
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &entries).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let path = part_7;
                    let desc = part_8;
                    if !world.is_true(&path).await? {
                        continue;
                    }
                    all_4.push(Val::tuple([path.clone(), desc.clone()]));
                }
                all_4
            })]),
        )
        .await
    })
}

/// `agent.runtime_self_protection:_protected`
fn protected(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "agent.runtime_self_protection:_protected_snapshot",
            Args::new([
                {
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([world.look_up("sys").await?, text("executable"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                {
                    let first_2 = call(
                        world,
                        "builtins:getattr",
                        Args::new([world.look_up("sys").await?, text("prefix"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
            ]),
        )
        .await
    })
}

/// `agent.runtime_self_protection:_overlaps`
fn overlaps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        if !world.is_true(&a).await? || !world.is_true(&b).await? {
            return Ok(Val::Bool(false));
        }
        let sep = world.look_up("os:sep").await?;
        Ok({
            let first_2 = Val::Bool(equal(world, &a, &b).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &a,
                            "startswith",
                            Args::new([op(world, Op::Add, &b, &sep).await?]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &b,
                                "startswith",
                                Args::new([op(world, Op::Add, &a, &sep).await?]),
                            )
                            .await?
                    }
                }
            }
        })
    })
}

/// `agent.runtime_self_protection:split_entry`
fn split_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let [part_1, part_2] = unpack(
            world,
            &call(world, "posixpath:splitdrive", Args::new([path.clone()])).await?,
        )
        .await?;
        let drive = part_1;
        let tail = part_2;
        let [part_5, part_6] = unpack(
            world,
            &call(
                world,
                "posixpath:split",
                Args::new([op(world, Op::Add, &drive, &{
                    let first_3 = world
                        .call(
                            &tail,
                            "rstrip",
                            Args::new([op(world, Op::Add, &world.look_up("os:sep").await?, &{
                                let first_4 = world.look_up("os:altsep").await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            })
                            .await?]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        item(
                            world,
                            &tail,
                            &slice(world, Val::None, Val::Int(1), Val::None).await?,
                        )
                        .await?
                    }
                })
                .await?]),
            )
            .await?,
        )
        .await?;
        let parent = part_5;
        let leaf = part_6;
        if (equal(world, &leaf, &text(".")).await?) && world.is_true(&parent).await? {
            return call(
                world,
                "agent.runtime_self_protection:split_entry",
                Args::new([parent.clone()]),
            )
            .await;
        }
        Ok(Val::tuple([parent.clone(), leaf.clone()]))
    })
}

/// `agent.runtime_self_protection:is_protected_path`
fn is_protected_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let follow = locals.take("follow");
        let mut resolved = Val::None;
        if world.is_true(&follow).await? {
            resolved = call(
                world,
                "agent.runtime_self_protection:_normalize_path",
                Args::new([path.clone()]),
            )
            .await?;
        } else {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "agent.runtime_self_protection:split_entry",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?;
            let parent = part_1;
            let leaf = part_2;
            resolved = call(
                world,
                "agent.runtime_self_protection:_normalize_path",
                Args::new([{
                    let first_3 = parent.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text(".")
                    }
                }]),
            )
            .await?;
            resolved = {
                let first_4 = resolved.clone();
                if world.is_true(&first_4).await? {
                    call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([resolved.clone(), leaf.clone()]),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    first_4
                }
            };
        }
        if !world.is_true(&resolved).await? {
            return Ok(Val::None);
        }
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "agent.runtime_self_protection:_protected",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            let protected = part_7;
            let description = part_8;
            if world
                .is_true(
                    &call(
                        world,
                        "agent.runtime_self_protection:_overlaps",
                        Args::new([resolved.clone(), protected.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(description.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:_split_words`
fn split_words(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "shlex:split", Args::new([segment.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world.call(&segment, "split", Args::default()).await?,
                    ));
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

/// `agent.runtime_self_protection:_strip_prefixes`
fn strip_prefixes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let words = locals.take("words");
        let mut out = call(world, "builtins:list", Args::new([words.clone()])).await?;
        while world.is_true(&out).await? {
            let first = item(world, &out, &Val::Int(0)).await?;
            if contains(
                world,
                &world
                    .look_up("agent.runtime_self_protection:_COMMAND_PREFIXES")
                    .await?,
                &first,
            )
            .await?
            {
                out = item(
                    world,
                    &out,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
                continue;
            }
            if (contains(world, &first, &text("=")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &first,
                                "startswith",
                                Args::new([Val::tuple([text("-"), text("/")])]),
                            )
                            .await?,
                    )
                    .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "re:match",
                            Args::new([text("^[A-Za-z_][A-Za-z0-9_]*="), first.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                out = item(
                    world,
                    &out,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
                continue;
            }
            break;
        }
        Ok(out.clone())
    })
}

/// `agent.runtime_self_protection:_version_spec_matches`
fn version_spec_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut spec = locals.take("spec");
        let version = locals.take("version");
        let uv_root_name = locals.take("uv_root_name");
        spec = world
            .call(
                &world.call(&spec, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&spec).await? {
            return Ok(Val::Bool(false));
        }
        if contains(
            world,
            &Val::tuple([text("--all"), text("-a"), text("all")]),
            &spec,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(&spec, "startswith", Args::new([text("-")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.call(&uv_root_name, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([spec.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = Val::Bool(equal(world, &spec, &version).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(&version, "startswith", Args::new([spec.clone()]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &item(
                                    world,
                                    &version,
                                    &slice(
                                        world,
                                        call(world, "builtins:len", Args::new([spec.clone()]))
                                            .await?,
                                        op(
                                            world,
                                            Op::Add,
                                            &call(world, "builtins:len", Args::new([spec.clone()]))
                                                .await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                &text("."),
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `agent.runtime_self_protection:_resolve_target`
fn resolve_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let cwd = locals.take("cwd");
        let word = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = raw.clone();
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
                "strip",
                Args::new([text("\"'")]),
            )
            .await?;
        if !world.is_true(&word).await?
            || world
                .is_true(
                    &call(
                        world,
                        "posixpath:isabs",
                        Args::new([call(
                            world,
                            "posixpath:expandvars",
                            Args::new([call(
                                world,
                                "posixpath:expanduser",
                                Args::new([word.clone()]),
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(word.clone());
        }
        Ok(if world.is_true(&cwd).await? {
            call(
                world,
                "posixpath:join",
                Args::new([cwd.clone(), word.clone()]),
            )
            .await?
        } else {
            word.clone()
        })
    })
}

/// `agent.runtime_self_protection:_DirectoryChange.destination`
fn directory_change_destination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwd = locals.take("cwd");
        if !(world.is_true(&world.get(&this, "target").await?).await?)
            || world
                .is_true(
                    &call(
                        world,
                        "posixpath:isabs",
                        Args::new([world.get(&this, "target").await?]),
                    )
                    .await?,
                )
                .await?
        {
            return world.get(&this, "target").await;
        }
        Ok(if world.is_true(&cwd).await? {
            call(
                world,
                "posixpath:join",
                Args::new([cwd.clone(), world.get(&this, "target").await?]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `agent.runtime_self_protection:_parse_directory_change`
fn parse_directory_change(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let words = locals.take("words");
        let segment = locals.take("segment");
        let home_known = locals.take("home_known");
        let name = world
            .call(
                &item(world, &words, &Val::Int(0)).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world
                .look_up("agent.runtime_self_protection:_DIRECTORY_POP_COMMANDS")
                .await?,
            &name,
        )
        .await?
        {
            return world
                .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                .await;
        }
        if (equal(world, &name, &text("pushd")).await?)
            && ((!equal(
                world,
                &call(world, "builtins:len", Args::new([words.clone()])).await?,
                &Val::Int(2),
            )
            .await?)
                || (contains(
                    world,
                    &text("+-"),
                    &item(
                        world,
                        &item(world, &words, &Val::Int(1)).await?,
                        &slice(world, Val::None, Val::Int(1), Val::None).await?,
                    )
                    .await?,
                )
                .await?))
        {
            return world
                .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                .await;
        }
        let [part_1, part_2] = unpack(world, &Val::tuple([list(vec![]), list(vec![])])).await?;
        let options = part_1;
        let operands = part_2;
        let mut each_3 = Each::of(
            world,
            &item(
                world,
                &words,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let word = thing_4;
            if contains(world, &Val::tuple([text("-"), text("--")]), &word).await? {
                return world
                    .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                    .await;
            }
            if world
                .is_true(
                    &world
                        .call(&word, "startswith", Args::new([text("-")]))
                        .await?,
                )
                .await?
                && !world.is_true(&operands).await?
            {
                world
                    .call(&options, "append", Args::new([word.clone()]))
                    .await?;
            } else if (equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "re:match",
                            Args::new([text("^/[A-Za-z]$"), word.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(&options, "append", Args::new([word.clone()]))
                    .await?;
            } else {
                world
                    .call(&operands, "append", Args::new([word.clone()]))
                    .await?;
            }
        }
        let target = if world.is_true(&operands).await? {
            item(world, &operands, &Val::Int(0)).await?
        } else {
            text("~")
        };
        if (contains(world, &target, &text("'")).await?)
            || (contains(world, &target, &text("\"")).await?)
        {
            return world
                .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "re:search",
                    Args::new([text("[$`%*?[]"), target.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world
                .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                .await;
        }
        let expanded = call(world, "posixpath:expanduser", Args::new([target.clone()])).await?;
        if world
            .is_true(
                &world
                    .call(&target, "startswith", Args::new([text("~")]))
                    .await?,
            )
            .await?
            && (world
                .is_true(
                    &world
                        .call(&expanded, "startswith", Args::new([text("~")]))
                        .await?,
                )
                .await?
                || !world.is_true(&home_known).await?
                || world
                    .is_true(
                        &call(
                            world,
                            "re:search",
                            Args::new([text("[\\\"'\\\\]"), segment.clone()]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return world
                .look_up("agent.runtime_self_protection:_UNKNOWN_DIRECTORY")
                .await;
        }
        let plain = {
            let first_9 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:len", Args::new([operands.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&first_9).await? {
                Val::Bool({
                    let mut found_5 = true;
                    let mut each_7 = Each::of(world, &options).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let o = thing_8;
                        if !(equal(world, &o, &text("-L")).await?) {
                            found_5 = false;
                            break 'search_6;
                        }
                    }
                    found_5
                })
            } else {
                first_9
            }
        };
        let physical = Val::Bool({
            let mut found_10 = false;
            let mut each_12 = Each::of(world, &options).await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let o = thing_13;
                if !(world
                    .is_true(&world.call(&o, "startswith", Args::new([text("-")])).await?)
                    .await?)
                {
                    continue;
                }
                if contains(world, &o, &text("P")).await? {
                    found_10 = true;
                    break 'search_11;
                }
            }
            found_10
        });
        call(
            world,
            "agent.runtime_self_protection:_DirectoryChange",
            Args::new([expanded.clone()])
                .with("plain", plain.clone())
                .with("physical", physical.clone()),
        )
        .await
    })
}

/// `agent.runtime_self_protection:_uv_uninstall_target`
fn uv_uninstall_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let words = locals.take("words");
        let protected = call(
            world,
            "agent.runtime_self_protection:_protected",
            Args::default(),
        )
        .await?;
        let uv_entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &protected).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let root_2 = part_4;
                let desc = part_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &desc,
                                "startswith",
                                Args::new([text("the uv-managed Python install")]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([root_2.clone(), desc.clone()]));
            }
            all_1
        });
        if !world.is_true(&uv_entries).await? {
            return Ok(Val::None);
        }
        let lowered = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &words).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let w = thing_8;
                all_6.push(world.call(&w, "lower", Args::default()).await?);
            }
            all_6
        });
        let mut uninstall_at = Val::None;
        let mut done_9 = block(async {
            let python_at = world
                .call(&lowered, "index", Args::new([text("python")]))
                .await?;
            uninstall_at = world
                .call(
                    &lowered,
                    "index",
                    Args::new([
                        text("uninstall"),
                        op(world, Op::Add, &python_at, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                done_9 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let specs = item(
            world,
            &words,
            &slice(
                world,
                op(world, Op::Add, &uninstall_at, &Val::Int(1)).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        let mut each_11 = Each::of(world, &uv_entries).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let root = part_13;
            let description = part_14;
            let m = world
                .call(
                    &world
                        .look_up("agent.runtime_self_protection:_UV_INSTALL_DIR_RE")
                        .await?,
                    "match",
                    Args::new([world
                        .call(&root, "replace", Args::new([text("\\"), text("/")]))
                        .await?]),
                )
                .await?;
            let version = if world.is_true(&m).await? {
                world
                    .call(&m, "group", Args::new([text("version")]))
                    .await?
            } else {
                text("")
            };
            let root_name = call(world, "posixpath:basename", Args::new([root.clone()])).await?;
            if {
                let mut found_15 = false;
                let mut each_17 = Each::of(world, &specs).await?;
                'search_16: while let Some(thing_18) = each_17.next(world).await? {
                    let spec = thing_18;
                    if world
                        .is_true(
                            &call(
                                world,
                                "agent.runtime_self_protection:_version_spec_matches",
                                Args::new([spec.clone(), version.clone(), root_name.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_15 = true;
                        break 'search_16;
                    }
                }
                found_15
            } {
                return Ok(description.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:command_deletes_runtime`
fn command_deletes_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        if !world.is_true(&command).await?
            || !(world
                .is_true(&world.call(&command, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let protected = call(
            world,
            "agent.runtime_self_protection:_protected",
            Args::default(),
        )
        .await?;
        if !world.is_true(&protected).await? {
            return Ok(Val::None);
        }
        let mut start = Val::None;
        let mut done_1 = block(async {
            start = call(
                world,
                "agent.runtime_self_protection:_normalize_path",
                Args::new([call(world, "os:getcwd", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    start = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let walk = call(
            world,
            "agent.runtime_self_protection:_ShellWalk",
            Args::new([Val::tuple([start.clone()])])
                .with(
                    "cdpath",
                    Val::Bool(
                        (contains(world, &command, &text("CDPATH")).await?)
                            || (!equal(
                                world,
                                &call(
                                    world,
                                    "os:environ.get",
                                    Args::new([text("CDPATH"), text("")]),
                                )
                                .await?,
                                &text(""),
                            )
                            .await?),
                    ),
                )
                .with(
                    "commented",
                    Val::Bool(
                        !call(
                            world,
                            "re:search",
                            Args::new([text("(?:^|[\\s;&|()])#"), command.clone()]),
                        )
                        .await?
                        .is_none(),
                    ),
                ),
        )
        .await?;
        let home_known = Val::Bool(
            call(
                world,
                "re:search",
                Args::new([text("\\bHOME\\b"), command.clone()]),
            )
            .await?
            .is_none(),
        );
        let parts = world
            .call(
                &world
                    .look_up("agent.runtime_self_protection:_SEGMENT_SEP_SPLIT_RE")
                    .await?,
                "split",
                Args::new([command.clone()]),
            )
            .await?;
        let mut change_ = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    Val::Int(2),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let index = thing_4;
            let segment = item(world, &parts, &index).await?;
            let joiner = if ordered(
                world,
                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                item(
                    world,
                    &parts,
                    &op(world, Op::Add, &index, &Val::Int(1)).await?,
                )
                .await?
            } else {
                text("")
            };
            let raw = call(
                world,
                "agent.runtime_self_protection:_split_words",
                Args::new([segment.clone()]),
            )
            .await?;
            let words = call(
                world,
                "agent.runtime_self_protection:_strip_prefixes",
                Args::new([raw.clone()]),
            )
            .await?;
            if !world.is_true(&raw).await? || (equal(world, &raw, &list(vec![text("\\")])).await?) {
                world
                    .set(
                        &walk,
                        "prev_joiner",
                        if equal(world, &world.get(&walk, "prev_joiner").await?, &text("|")).await?
                        {
                            text("|")
                        } else {
                            joiner.clone()
                        },
                    )
                    .await?;
                continue;
            }
            if !world.is_true(&words).await? {
                world.set(&walk, "trusted", Val::Bool(false)).await?;
                world
                    .call(
                        &walk,
                        "step",
                        Args::new([
                            world.get(&walk, "cwds").await?,
                            Val::Bool(false),
                            joiner.clone(),
                        ]),
                    )
                    .await?;
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "agent.runtime_self_protection:_is_directory_change",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                )
                .await?
                && (!contains(
                    world,
                    &Val::tuple([world.get(&walk, "prev_joiner").await?, joiner.clone()]),
                    &text("|"),
                )
                .await?)
            {
                change_ = call(
                    world,
                    "agent.runtime_self_protection:_parse_directory_change",
                    Args::new([raw.clone()])
                        .with("segment", segment.clone())
                        .with("home_known", home_known.clone()),
                )
                .await?;
                world
                    .call(
                        &walk,
                        "step",
                        Args::default()
                            .all(
                                &world
                                    .call(
                                        &walk,
                                        "after_directory_change",
                                        Args::new([change_.clone()]),
                                    )
                                    .await?,
                                world,
                            )
                            .await?
                            .and(joiner.clone()),
                    )
                    .await?;
                continue;
            }
            let hit = call(
                world,
                "agent.runtime_self_protection:_segment_deletes_runtime",
                Args::new([
                    segment.clone(),
                    words.clone(),
                    world
                        .call(
                            &call(
                                world,
                                "posixpath:basename",
                                Args::new([item(world, &words, &Val::Int(0)).await?]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    world.get(&walk, "cwds").await?,
                ]),
            )
            .await?;
            if world.is_true(&hit).await? {
                return Ok(hit.clone());
            }
            world.set(&walk, "trusted", Val::Bool(false)).await?;
            let unmodeled_cd = call(
                world,
                "re:search",
                Args::new([
                    text("(?<![\\w./-])(?:cd|pushd|popd)(?![\\w./-])"),
                    segment.clone(),
                ]),
            )
            .await?;
            world
                .call(
                    &walk,
                    "step",
                    Args::new([
                        if world.is_true(&unmodeled_cd).await? {
                            call(
                                world,
                                "agent.runtime_self_protection:_cap",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &world.get(&walk, "cwds").await?,
                                    &Val::tuple([text("")]),
                                )
                                .await?]),
                            )
                            .await?
                        } else {
                            world.get(&walk, "cwds").await?
                        },
                        Val::Bool(false),
                        joiner.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:_cap`
fn cap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut cwds = locals.take("cwds");
        cwds = call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([cwds.clone()]),
                )
                .await?]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cwds.clone()])).await?,
            &world
                .look_up("agent.runtime_self_protection:_MAX_CANDIDATE_CWDS")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(cwds.clone());
        }
        call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([op(
                        world,
                        Op::Add,
                        &Val::tuple([text("")]),
                        &item(
                            world,
                            &cwds,
                            &slice(
                                world,
                                negative(
                                    world,
                                    &op(
                                        world,
                                        Op::Floor,
                                        &world
                                            .look_up(
                                                "agent.runtime_self_protection:_MAX_CANDIDATE_CWDS",
                                            )
                                            .await?,
                                        &Val::Int(2),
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
                    )
                    .await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.runtime_self_protection:_is_directory_change`
fn is_directory_change(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !world.is_true(&raw).await? {
            return Ok(Val::Bool(false));
        }
        let name = if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            world
                .call(
                    &item(world, &raw, &Val::Int(0)).await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            item(world, &raw, &Val::Int(0)).await?
        };
        Ok(Val::Bool(
            (contains(
                world,
                &world
                    .look_up("agent.runtime_self_protection:_DIRECTORY_CHANGE_COMMANDS")
                    .await?,
                &name,
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("agent.runtime_self_protection:_DIRECTORY_POP_COMMANDS")
                        .await?,
                    &name,
                )
                .await?),
        ))
    })
}

/// `agent.runtime_self_protection:_ShellWalk.__init__`
fn shell_walk_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwds = locals.take("cwds");
        let cdpath = locals.take("cdpath");
        let commented = locals.take("commented");
        world.set(&this, "cwds", cwds.clone()).await?;
        world.set(&this, "list_cwds", cwds.clone()).await?;
        world.set(&this, "list_certain", Val::Bool(true)).await?;
        world.set(&this, "list_has_or", Val::Bool(false)).await?;
        world.set(&this, "trusted", Val::Bool(true)).await?;
        world.set(&this, "cdpath", cdpath.clone()).await?;
        world.set(&this, "commented", commented.clone()).await?;
        world.set(&this, "prev_joiner", text("")).await?;
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:_ShellWalk.after_directory_change`
fn shell_walk_after_directory_change(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let change_ = locals.take("change");
        let moved = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &world.get(&this, "cwds").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let cwd = thing_3;
                        all_1.push(
                            world
                                .call(&change_, "destination", Args::new([cwd.clone()]))
                                .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await?,
            &if world
                .is_true(&world.get(&change_, "physical").await?)
                .await?
            {
                Val::tuple([text("")])
            } else {
                Val::tuple([])
            },
        )
        .await?;
        if world.is_true(&world.get(&this, "cdpath").await?).await?
            && world.is_true(&world.get(&change_, "target").await?).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:isabs",
                        Args::new([world.get(&change_, "target").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "agent.runtime_self_protection:_cap",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &world.get(&this, "cwds").await?, &moved).await?,
                        &Val::tuple([text("")]),
                    )
                    .await?]),
                )
                .await?,
                Val::Bool(false),
            ]));
        }
        let mut reachable = Val::None;
        if world.is_true(&world.get(&this, "trusted").await?).await? {
            reachable = {
                let first_4 = call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &moved).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let t = thing_7;
                            if !(!world.is_true(&t).await?
                                || world
                                    .is_true(
                                        &call(
                                            world,
                                            "agent.runtime_self_protection:_enterable",
                                            Args::new([t.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?)
                            {
                                continue;
                            }
                            all_5.push(t.clone());
                        }
                        all_5
                    })]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([text("")])
                }
            };
        } else {
            reachable = moved.clone();
        }
        if world
            .is_true(&world.get(&this, "list_has_or").await?)
            .await?
            || world.is_true(&world.get(&this, "commented").await?).await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "agent.runtime_self_protection:_cap",
                    Args::new([
                        op(world, Op::Add, &world.get(&this, "cwds").await?, &reachable).await?,
                    ]),
                )
                .await?,
                Val::Bool(false),
            ]));
        }
        let certain = {
            let first_11 = world.get(&this, "trusted").await?;
            if world.is_true(&first_11).await? {
                {
                    let first_10 = world.get(&change_, "plain").await?;
                    if world.is_true(&first_10).await? {
                        {
                            let first_9 =
                                call(world, "builtins:bool", Args::new([moved.clone()])).await?;
                            if world.is_true(&first_9).await? {
                                {
                                    let first_8 =
                                        call(world, "builtins:all", Args::new([moved.clone()]))
                                            .await?;
                                    if world.is_true(&first_8).await? {
                                        Val::Bool(equal(world, &reachable, &moved).await?)
                                    } else {
                                        first_8
                                    }
                                }
                            } else {
                                first_9
                            }
                        }
                    } else {
                        first_10
                    }
                }
            } else {
                first_11
            }
        };
        Ok(Val::tuple([
            call(
                world,
                "agent.runtime_self_protection:_cap",
                Args::new([reachable.clone()]),
            )
            .await?,
            certain.clone(),
        ]))
    })
}

/// `agent.runtime_self_protection:_ShellWalk.step`
fn shell_walk_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let after = locals.take("after");
        let certain = locals.take("certain");
        let joiner = locals.take("joiner");
        world
            .set(&this, "list_certain", {
                let first_1 = world.get(&this, "list_certain").await?;
                if world.is_true(&first_1).await? {
                    certain.clone()
                } else {
                    first_1
                }
            })
            .await?;
        world
            .set(
                &this,
                "list_cwds",
                call(
                    world,
                    "agent.runtime_self_protection:_cap",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&this, "list_cwds").await?,
                        &after,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        if contains(world, &Val::tuple([text("&&"), text("|")]), &joiner).await? {
            world.set(&this, "cwds", after.clone()).await?;
        } else if equal(world, &joiner, &text("||")).await? {
            world
                .set(&this, "cwds", world.get(&this, "list_cwds").await?)
                .await?;
            world.set(&this, "list_has_or", Val::Bool(true)).await?;
        } else {
            world
                .set(
                    &this,
                    "cwds",
                    if world
                        .is_true(&world.get(&this, "list_certain").await?)
                        .await?
                    {
                        after.clone()
                    } else {
                        world.get(&this, "list_cwds").await?
                    },
                )
                .await?;
            world
                .set(&this, "list_cwds", world.get(&this, "cwds").await?)
                .await?;
            world.set(&this, "list_certain", Val::Bool(true)).await?;
            world.set(&this, "list_has_or", Val::Bool(false)).await?;
        }
        world.set(&this, "prev_joiner", joiner.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.runtime_self_protection:_enterable`
fn enterable(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `agent.runtime_self_protection:_segment_deletes_runtime`
fn segment_deletes_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segment = locals.take("segment");
        let words = locals.take("words");
        let name = locals.take("name");
        let cwds = locals.take("cwds");
        if equal(world, &name, &text("uv")).await? {
            return call(
                world,
                "agent.runtime_self_protection:_uv_uninstall_target",
                Args::new([words.clone()]),
            )
            .await;
        }
        if (!contains(
            world,
            &world
                .look_up("agent.runtime_self_protection:_DELETING_COMMANDS")
                .await?,
            &name,
        )
        .await?)
            && !((equal(world, &name, &text("find")).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("agent.runtime_self_protection:_FIND_DELETE_RE")
                                    .await?,
                                "search",
                                Args::new([segment.clone()]),
                            )
                            .await?,
                    )
                    .await?)
        {
            return Ok(Val::None);
        }
        let mut cwd = Val::None;
        let mut hit = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .iterator(&list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &item(
                            world,
                            &words,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let word_2 = thing_5;
                        if !(!(world
                            .is_true(
                                &world
                                    .call(&word_2, "startswith", Args::new([text("-")]))
                                    .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_3.push(word_2.clone());
                    }
                    all_3
                }))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let word = thing_2;
            let mut each_6 = Each::of(world, &cwds).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                cwd = thing_7;
                hit = call(
                    world,
                    "agent.runtime_self_protection:is_protected_path",
                    Args::new([call(
                        world,
                        "agent.runtime_self_protection:_resolve_target",
                        Args::new([word.clone(), cwd.clone()]),
                    )
                    .await?]),
                )
                .await?;
                if world.is_true(&hit).await? {
                    return Ok(hit.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.runtime_self_protection:_normalize_path",
        normalize_path
    ),
    code!("agent.runtime_self_protection:_pyvenv_home", pyvenv_home),
    code!(
        "agent.runtime_self_protection:_protected_snapshot",
        protected_snapshot
    ),
    code!("agent.runtime_self_protection:_protected", protected),
    code!("agent.runtime_self_protection:_overlaps", overlaps),
    code!("agent.runtime_self_protection:split_entry", split_entry),
    code!(
        "agent.runtime_self_protection:is_protected_path",
        is_protected_path
    ),
    code!("agent.runtime_self_protection:_split_words", split_words),
    code!(
        "agent.runtime_self_protection:_strip_prefixes",
        strip_prefixes
    ),
    code!(
        "agent.runtime_self_protection:_version_spec_matches",
        version_spec_matches
    ),
    code!(
        "agent.runtime_self_protection:_resolve_target",
        resolve_target
    ),
    code!(
        "agent.runtime_self_protection:_DirectoryChange.destination",
        directory_change_destination
    ),
    code!(
        "agent.runtime_self_protection:_parse_directory_change",
        parse_directory_change
    ),
    code!(
        "agent.runtime_self_protection:_uv_uninstall_target",
        uv_uninstall_target
    ),
    code!(
        "agent.runtime_self_protection:command_deletes_runtime",
        command_deletes_runtime
    ),
    code!("agent.runtime_self_protection:_cap", cap),
    code!(
        "agent.runtime_self_protection:_is_directory_change",
        is_directory_change
    ),
    code!(
        "agent.runtime_self_protection:_ShellWalk.__init__",
        shell_walk_init
    ),
    code!(
        "agent.runtime_self_protection:_ShellWalk.after_directory_change",
        shell_walk_after_directory_change
    ),
    code!(
        "agent.runtime_self_protection:_ShellWalk.step",
        shell_walk_step
    ),
    code!("agent.runtime_self_protection:_enterable", enterable),
    code!(
        "agent.runtime_self_protection:_segment_deletes_runtime",
        segment_deletes_runtime
    ),
];
