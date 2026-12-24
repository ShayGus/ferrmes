//! `agent.session_worktrees` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.session_worktrees:git_toplevel`
fn git_toplevel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut current = Val::None;
        let mut done_1 = block(async {
            current = call(
                world,
                "agent.session_worktrees:Path",
                Args::new([call(
                    world,
                    "posixpath:realpath",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([path.clone()])).await?,
                    ]),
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
        if !(world
            .is_true(&world.call(&current, "is_dir", Args::default()).await?)
            .await?)
        {
            current = world.get(&current, "parent").await?;
        }
        let mut each_3 = Each::of(
            world,
            &Val::tuple({
                let mut all_5 = Vec::new();
                all_5.push(current.clone());
                all_5.extend(world.items(&world.get(&current, "parents").await?).await?);
                all_5
            }),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let candidate = thing_4;
            if world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &candidate, &text(".git")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return call(world, "builtins:str", Args::new([candidate.clone()])).await;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.session_worktrees:_git_dir`
fn git_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let marker = op(
            world,
            Op::Div,
            &call(
                world,
                "agent.session_worktrees:Path",
                Args::new([root.clone()]),
            )
            .await?,
            &text(".git"),
        )
        .await?;
        if !(world
            .is_true(&world.call(&marker, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(marker.clone());
        }
        let pointer = world
            .call(
                &world
                    .call(
                        &marker,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&pointer, "startswith", Args::new([text("gitdir:")]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("not a gitdir pointer: ");
                        shown_1 += &shown(world, &marker, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let git_dir = call(
            world,
            "agent.session_worktrees:Path",
            Args::new([world
                .call(
                    &item(
                        world,
                        &pointer,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([text("gitdir:")])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        Ok(
            if world
                .is_true(&world.call(&git_dir, "is_absolute", Args::default()).await?)
                .await?
            {
                git_dir.clone()
            } else {
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "agent.session_worktrees:Path",
                                Args::new([root.clone()]),
                            )
                            .await?,
                            &git_dir,
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?
            },
        )
    })
}

/// `agent.session_worktrees:head_branch`
fn head_branch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut head = Val::None;
        let mut done_1 = block(async {
            head = world
                .call(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &call(
                                    world,
                                    "agent.session_worktrees:_git_dir",
                                    Args::new([root.clone()]),
                                )
                                .await?,
                                &text("HEAD"),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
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
        let prefix = text("ref: refs/heads/");
        Ok(
            if world
                .is_true(
                    &world
                        .call(&head, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                item(
                    world,
                    &head,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `agent.session_worktrees:_registered_checkout`
fn registered_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let common_dir = locals.take("common_dir");
        let folders = locals.take("folders");
        let mut each_1 = Each::of(world, &folders).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let folder = thing_2;
            let top = call(
                world,
                "agent.session_worktrees:git_toplevel",
                Args::new([folder.clone()]),
            )
            .await?;
            if world.is_true(&top).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &call(
                                        world,
                                        "agent.session_worktrees:Path",
                                        Args::new([top.clone()]),
                                    )
                                    .await?,
                                    &text(".git"),
                                )
                                .await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                let mut done_3 = block(async {
                    if equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "agent.session_worktrees:_git_dir",
                                    Args::new([top.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &common_dir,
                    )
                    .await?
                    {
                        return Ok(Flow::Return(top.clone()));
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(
                        world,
                        &error_4,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:ValueError")?,
                            world.name("builtins:RuntimeError")?,
                        ]),
                    )
                    .await?
                    {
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
        }
        Ok(Val::None)
    })
}

/// `agent.session_worktrees:main_checkout`
fn main_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let folders = locals.take("folders");
        let mut common_dir = Val::None;
        let mut done_1 = block(async {
            let git_dir = call(
                world,
                "agent.session_worktrees:_git_dir",
                Args::new([root.clone()]),
            )
            .await?;
            let common = world
                .call(
                    &world
                        .call(
                            &op(world, Op::Div, &git_dir, &text("commondir")).await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            common_dir = world
                .call(
                    &op(world, Op::Div, &git_dir, &common).await?,
                    "resolve",
                    Args::default(),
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
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(root.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let registered = call(
            world,
            "agent.session_worktrees:_registered_checkout",
            Args::new([common_dir.clone(), folders.clone()]),
        )
        .await?;
        if world.is_true(&registered).await? {
            return Ok(registered.clone());
        }
        Ok(
            if equal(world, &world.get(&common_dir, "name").await?, &text(".git")).await? {
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&common_dir, "parent").await?]),
                )
                .await?
            } else {
                root.clone()
            },
        )
    })
}

/// `agent.session_worktrees:_git_c_operands`
fn git_c_operands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut tokens = Val::None;
        let mut done_1 = block(async {
            let lexer = call(
                world,
                "shlex:shlex",
                Args::new([command.clone()])
                    .with("posix", Val::Bool(true))
                    .with("punctuation_chars", Val::Bool(true)),
            )
            .await?;
            world
                .set(&lexer, "whitespace_split", Val::Bool(true))
                .await?;
            tokens = call(world, "builtins:list", Args::new([lexer.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        let [part_3, part_4] = unpack(world, &Val::tuple([list(vec![]), Val::Int(0)])).await?;
        let found = part_3;
        let mut index = part_4;
        while ordered(
            world,
            &index,
            &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if !equal(world, &item(world, &tokens, &index).await?, &text("git")).await? {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                continue;
            }
            index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            while (ordered(
                world,
                &index,
                &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &item(world, &tokens, &index).await?,
                                "startswith",
                                Args::new([text("-")]),
                            )
                            .await?,
                    )
                    .await?
                && (!contains(
                    world,
                    &world
                        .look_up("agent.session_worktrees:_SHELL_BREAKS")
                        .await?,
                    &item(world, &tokens, &index).await?,
                )
                .await?)
            {
                if (equal(world, &item(world, &tokens, &index).await?, &text("-C")).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &index, &Val::Int(1)).await?,
                        &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    world
                        .call(
                            &found,
                            "append",
                            Args::new([item(
                                world,
                                &tokens,
                                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                            )
                            .await?]),
                        )
                        .await?;
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                } else if contains(
                    world,
                    &world
                        .look_up("agent.session_worktrees:_GIT_VALUE_OPTIONS")
                        .await?,
                    &item(world, &tokens, &index).await?,
                )
                .await?
                {
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                }
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            }
        }
        Ok(found.clone())
    })
}

/// `agent.session_worktrees:_resolve`
fn resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let base = locals.take("base");
        if !(world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&raw, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut path = call(
            world,
            "posixpath:expanduser",
            Args::new([world.call(&raw, "strip", Args::default()).await?]),
        )
        .await?;
        if !(world
            .is_true(&call(world, "posixpath:isabs", Args::new([path.clone()])).await?)
            .await?)
        {
            if !world.is_true(&base).await? {
                return Ok(Val::None);
            }
            path = call(
                world,
                "posixpath:join",
                Args::new([base.clone(), path.clone()]),
            )
            .await?;
        }
        call(world, "posixpath:normpath", Args::new([path.clone()])).await
    })
}

/// `agent.session_worktrees:_finished_in`
fn finished_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        if !(world
            .is_instance(&result, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&result, "startswith", Args::new([text("{")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut moved = Val::None;
        let mut done_1 = block(async {
            moved = world
                .call(
                    &call(world, "json:loads", Args::new([result.clone()])).await?,
                    "get",
                    Args::new([text("cwd")]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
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
                .is_instance(&moved, &world.name("builtins:str")?)
                .await?
                && world.is_true(&moved).await?
            {
                moved.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.session_worktrees:_git_c_dir`
fn git_c_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operand = locals.take("operand");
        let bases = locals.take("bases");
        let candidates = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &bases).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let base = thing_6;
                            all_4.push(
                                call(
                                    world,
                                    "agent.session_worktrees:_resolve",
                                    Args::new([operand.clone(), base.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if !world.is_true(&path).await? {
                    continue;
                }
                all_1.push(path.clone());
            }
            all_1
        });
        Ok({
            let mut found_7 = None;
            let mut each_9 = Each::of(world, &candidates).await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let path = thing_10;
                if !(world
                    .is_true(&call(world, "posixpath:isdir", Args::new([path.clone()])).await?)
                    .await?)
                {
                    continue;
                }
                found_7 = Some(path.clone());
                break 'search_8;
            }
            match found_7 {
                Some(found_7) => found_7,
                None => Val::None,
            }
        })
    })
}

/// `agent.session_worktrees:_terminal_dirs`
fn terminal_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let result = locals.take("result");
        let base = {
            let first_1 = call(
                world,
                "agent.session_worktrees:_resolve",
                Args::new([
                    world
                        .call(&args_, "get", Args::new([text("workdir")]))
                        .await?,
                    cwd.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                cwd.clone()
            }
        };
        let finished = call(
            world,
            "agent.session_worktrees:_finished_in",
            Args::new([result.clone()]),
        )
        .await?;
        let dirs = if world.is_true(&base).await? {
            list(vec![base.clone()])
        } else {
            list(vec![])
        };
        let command = world
            .call(&args_, "get", Args::new([text("command")]))
            .await?;
        if world
            .is_instance(&command, &world.name("builtins:str")?)
            .await?
            && (contains(world, &command, &text("git")).await?)
        {
            let bases = list({
                let mut all_2 = Vec::new();
                let mut each_3 =
                    Each::of(world, &Val::tuple([finished.clone(), base.clone()])).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let path = thing_4;
                    if !world.is_true(&path).await? {
                        continue;
                    }
                    all_2.push(path.clone());
                }
                all_2
            });
            world
                .call(
                    &dirs,
                    "extend",
                    Args::new([call(
                        world,
                        "builtins:filter",
                        Args::new([
                            Val::None,
                            list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "agent.session_worktrees:_git_c_operands",
                                        Args::new([command.clone()]),
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let operand = thing_7;
                                    all_5.push(
                                        call(
                                            world,
                                            "agent.session_worktrees:_git_c_dir",
                                            Args::new([operand.clone(), bases.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_5
                            }),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(if world.is_true(&finished).await? {
            list({
                let mut all_8 = Vec::new();
                all_8.extend(world.items(&dirs).await?);
                all_8.push(finished.clone());
                all_8
            })
        } else {
            dirs.clone()
        })
    })
}

/// `agent.session_worktrees:_file_dirs`
fn file_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let result = locals.take("result");
        let extract_landed_file_mutation_paths = world
            .look_up("agent.tool_dispatch_helpers:_extract_landed_file_mutation_paths")
            .await?;
        let paths = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &extract_landed_file_mutation_paths,
                            "__call__",
                            Args::new([tool_name.clone(), args_.clone(), result.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let raw = thing_3;
                    all_1.push(
                        call(
                            world,
                            "agent.session_worktrees:_resolve",
                            Args::new([raw.clone(), cwd.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            }))
            .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &paths).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let path = thing_6;
                if !world.is_true(&path).await? {
                    continue;
                }
                all_4.push(call(world, "posixpath:dirname", Args::new([path.clone()])).await?);
            }
            all_4
        }))
    })
}

/// `agent.session_worktrees:stored_entries`
fn stored_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &value).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(world
                    .is_instance(&row, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_instance(
                            &world.call(&row, "get", Args::new([text("path")])).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                    && world
                        .is_true(&item(world, &row, &text("path")).await?)
                        .await?)
                {
                    continue;
                }
                all_1.push(row.clone());
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.session_worktrees:git_toplevel", git_toplevel),
    code!("agent.session_worktrees:_git_dir", git_dir),
    code!("agent.session_worktrees:head_branch", head_branch),
    code!(
        "agent.session_worktrees:_registered_checkout",
        registered_checkout
    ),
    code!("agent.session_worktrees:main_checkout", main_checkout),
    code!("agent.session_worktrees:_git_c_operands", git_c_operands),
    code!("agent.session_worktrees:_resolve", resolve),
    code!("agent.session_worktrees:_finished_in", finished_in),
    code!("agent.session_worktrees:_git_c_dir", git_c_dir),
    code!("agent.session_worktrees:_terminal_dirs", terminal_dirs),
    code!("agent.session_worktrees:_file_dirs", file_dirs),
    code!("agent.session_worktrees:stored_entries", stored_entries),
];
