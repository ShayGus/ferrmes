//! `hermes_cli.worktree_ops` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_ops:_git`
fn git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let timeout = locals.take("timeout");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "subprocess:run",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push(text("git"));
                all_1.extend(world.items(&args_).await?);
                all_1
            })])
            .with("capture_output", Val::Bool(true))
            .with("text", Val::Bool(true))
            .with("encoding", text("utf-8"))
            .with("errors", text("replace"))
            .with("timeout", timeout.clone())
            .with("cwd", cwd.clone())
            .all_named(&kwargs, world)
            .await?,
        )
        .await
    })
}

/// `hermes_cli.worktree_ops:_git_out`
fn git_out(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let timeout = locals.take("timeout");
        let kwargs = locals.take("kwargs");
        let result = call(
            world,
            "hermes_cli.worktree_ops:_git",
            Args::new([args_.clone(), cwd.clone()])
                .with("timeout", timeout.clone())
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(
            if equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&result, "stdout").await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.worktree_ops:_git_quiet`
fn git_quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cwd = locals.take("cwd");
        let timeout = locals.take("timeout");
        let log = locals.take("log");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.worktree_ops:_git",
                Args::new([args_.clone(), cwd.clone()])
                    .with("timeout", timeout.clone())
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&log).await? {
                        world
                            .call(
                                &world.look_up("hermes_cli.worktree_ops:logger").await?,
                                "debug",
                                Args::new([text("%s: %s"), log.clone(), e.clone()]),
                            )
                            .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_worktreeinclude_entries`
fn worktreeinclude_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let include_file = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.worktree_ops:Path",
                Args::new([repo_root.clone()]),
            )
            .await?,
            &text(".worktreeinclude"),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&include_file, "is_file", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let entries = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &include_file,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8-sig"))
                                .with("errors", text("replace")),
                        )
                        .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let entry = world.call(&line, "strip", Args::default()).await?;
            if world.is_true(&entry).await?
                && !(world
                    .is_true(
                        &world
                            .call(&entry, "startswith", Args::new([text("#")]))
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&entries, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.worktree_ops:_worktree_local_trunk`
fn worktree_local_trunk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.worktree_ops:_LOCAL_TRUNK_CANDIDATES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.worktree_ops:_git_out",
                        Args::new([
                            list(vec![
                                text("rev-parse"),
                                text("--verify"),
                                text("--quiet"),
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("refs/heads/");
                                    shown_3 += &shown(world, &name, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                            ]),
                            path.clone(),
                        ])
                        .with("timeout", timeout.clone()),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(name.clone());
            }
        }
        let porcelain = {
            let first_4 = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![text("worktree"), text("list"), text("--porcelain")]),
                    path.clone(),
                ])
                .with("timeout", timeout.clone()),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                text("")
            }
        };
        let mut each_5 = Each::of(
            world,
            &world
                .call(
                    &item(
                        world,
                        &world
                            .call(&porcelain, "split", Args::new([text("\n\n"), Val::Int(1)]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let line = thing_6;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("branch refs/heads/")]))
                        .await?,
                )
                .await?
            {
                return Ok({
                    let first_7 = world
                        .call(
                            &item(
                                world,
                                &line,
                                &slice(
                                    world,
                                    call(
                                        world,
                                        "builtins:len",
                                        Args::new([text("branch refs/heads/")]),
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::None
                    }
                });
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_worktree_merge_base_ref`
fn worktree_merge_base_ref(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.worktree_ops:_REMOTE_TRUNK_CANDIDATES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let cand = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.worktree_ops:_git_out",
                        Args::new([
                            list(vec![
                                text("rev-parse"),
                                text("--verify"),
                                text("--quiet"),
                                cand.clone(),
                            ]),
                            path.clone(),
                        ])
                        .with("timeout", timeout.clone()),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(cand.clone());
            }
        }
        if equal(
            world,
            &call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![
                        text("for-each-ref"),
                        text("--format=%(refname)"),
                        text("refs/remotes"),
                    ]),
                    path.clone(),
                ])
                .with("timeout", timeout.clone()),
            )
            .await?,
            &text(""),
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.worktree_ops:_worktree_local_trunk",
                Args::new([path.clone()]).with("timeout", timeout.clone()),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_worktree_has_unpushed_commits`
fn worktree_has_unpushed_commits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let mut done_1 = block(async {
            let remote_refs = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![
                        text("for-each-ref"),
                        text("--format=%(refname)"),
                        text("refs/remotes"),
                    ]),
                    worktree_path.clone(),
                ])
                .with("timeout", timeout.clone()),
            )
            .await?;
            if remote_refs.is_none() {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let mut baseline = list(vec![text("--remotes")]);
            if !world.is_true(&remote_refs).await? {
                let trunk = call(
                    world,
                    "hermes_cli.worktree_ops:_worktree_local_trunk",
                    Args::new([worktree_path.clone()]).with("timeout", timeout.clone()),
                )
                .await?;
                if trunk.is_none() {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                baseline = list(vec![trunk.clone()]);
            }
            let unpushed = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list({
                        let mut all_2 = Vec::new();
                        all_2.push(text("log"));
                        all_2.push(text("--no-show-signature"));
                        all_2.push(text("--oneline"));
                        all_2.push(text("HEAD"));
                        all_2.push(text("--not"));
                        all_2.extend(world.items(&baseline).await?);
                        all_2
                    }),
                    worktree_path.clone(),
                ])
                .with("timeout", timeout.clone()),
            )
            .await?;
            return Ok(Flow::Return({
                let first_3 = Val::Bool(unpushed.is_none());
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(world, "builtins:bool", Args::new([unpushed.clone()])).await?
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_include_symlink_paths`
fn include_symlink_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let repo_root = locals.take("repo_root");
        let root = call(
            world,
            "hermes_cli.worktree_ops:Path",
            Args::new([repo_root.clone()]),
        )
        .await?;
        let wt = call(
            world,
            "hermes_cli.worktree_ops:Path",
            Args::new([worktree_path.clone()]),
        )
        .await?;
        let paths = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.worktree_ops:_worktreeinclude_entries",
                Args::new([root.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let dst = op(world, Op::Div, &wt, &entry).await?;
            if world
                .is_true(&world.call(&dst, "is_symlink", Args::default()).await?)
                .await?
                && (equal(
                    world,
                    &world.call(&dst, "resolve", Args::default()).await?,
                    &world
                        .call(
                            &op(world, Op::Div, &root, &entry).await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &paths,
                        "add",
                        Args::new([world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "hermes_cli.worktree_ops:Path",
                                            Args::new([entry.clone()]),
                                        )
                                        .await?,
                                        "as_posix",
                                        Args::default(),
                                    )
                                    .await?,
                                "rstrip",
                                Args::new([text("/")]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(paths.clone())
    })
}

/// `hermes_cli.worktree_ops:_worktree_is_dirty`
fn worktree_is_dirty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let repo_root = locals.take("repo_root");
        let timeout = locals.take("timeout");
        let mut done_1 = block(async {
            let [part_3, part_4] = unpack(world, &{
                let first_2 = call(
                    world,
                    "hermes_cli.worktree_ops:workspace_git",
                    Args::new([worktree_path.clone()]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::tuple([Val::None, Val::None])
                }
            })
            .await?;
            let git = part_3;
            let env = part_4;
            if env.is_none() {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let result = call(
                world,
                "hermes_cli.worktree_ops:_git",
                Args::new([
                    list(vec![
                        text("status"),
                        text("--porcelain"),
                        text("-z"),
                        text("--untracked-files=normal"),
                    ]),
                    worktree_path.clone(),
                ])
                .with("timeout", timeout.clone())
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("env", env.clone())
                .with("executable", git.clone()),
            )
            .await?;
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let entries = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&result, "stdout").await?,
                            "split",
                            Args::new([text("\u{0}")]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let e = thing_7;
                    if !world.is_true(&e).await? {
                        continue;
                    }
                    all_5.push(e.clone());
                }
                all_5
            });
            if !world.is_true(&entries).await? {
                let hidden_index_edits = world
                    .look_up("hermes_cli.worktree_retention:hidden_index_edits")
                    .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &hidden_index_edits,
                                "__call__",
                                Args::new([worktree_path.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
                ));
            }
            if {
                let mut found_8 = false;
                let mut each_10 = Each::of(world, &entries).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let e = thing_11;
                    if !(world
                        .is_true(
                            &world
                                .call(&e, "startswith", Args::new([text("?? ")]))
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
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let include_links = call(
                world,
                "hermes_cli.worktree_ops:_include_symlink_paths",
                Args::new([worktree_path.clone(), repo_root.clone()]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool({
                let mut found_12 = false;
                let mut each_14 = Each::of(world, &entries).await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let e = thing_15;
                    if !contains(
                        world,
                        &include_links,
                        &world
                            .call(
                                &item(
                                    world,
                                    &e,
                                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                                )
                                .await?,
                                "rstrip",
                                Args::new([text("/")]),
                            )
                            .await?,
                    )
                    .await?
                    {
                        found_12 = true;
                        break 'search_13;
                    }
                }
                found_12
            })));
        })
        .await;
        if let Err(error_16) = &done_1 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_repo_is_shallow`
fn repo_is_shallow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_path = locals.take("repo_path");
        let timeout = locals.take("timeout");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.worktree_ops:_git_out",
                        Args::new([
                            list(vec![text("rev-parse"), text("--is-shallow-repository")]),
                            repo_path.clone(),
                        ])
                        .with("timeout", timeout.clone()),
                    )
                    .await?,
                    &text("true"),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_deepen_shallow_repo`
fn deepen_shallow_repo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let timeout = locals.take("timeout");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.worktree_ops:_repo_is_shallow",
                    Args::new([repo_root.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let remotes = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([list(vec![text("remote")]), repo_root.clone()]),
            )
            .await?;
            let guarded = call(
                world,
                "hermes_cli.worktree_ops:workspace_git",
                Args::new([repo_root.clone()]),
            )
            .await?;
            if !world.is_true(&remotes).await? || guarded.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let [part_2, part_3] = unpack(world, &guarded).await?;
            let git = part_2;
            let env = part_3;
            let names = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world.call(&remotes, "splitlines", Args::default()).await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let r = thing_6;
                    if !(world
                        .is_true(&world.call(&r, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(world.call(&r, "strip", Args::default()).await?);
                }
                all_4
            });
            let remote = if contains(world, &names, &text("origin")).await? {
                text("origin")
            } else {
                item(world, &names, &Val::Int(0)).await?
            };
            let done_7 = block(async {
                let attempts = if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.worktree_ops:supports_no_lazy_fetch",
                            Args::new([git.clone(), env.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    Val::tuple([list(vec![text("--filter=blob:none")]), list(vec![])])
                } else {
                    Val::tuple([list(vec![])])
                };
                let mut result = Val::None;
                let mut each_8 = Each::of(world, &attempts).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let extra = thing_9;
                    let mut done_10 = block(async {
                        result = call(
                            world,
                            "hermes_cli.worktree_ops:_git",
                            Args::new([
                                list({
                                    let mut all_11 = Vec::new();
                                    all_11.push(text("fetch"));
                                    all_11.extend(
                                        world
                                            .items(
                                                &world
                                                    .look_up(
                                                        "hermes_cli.worktree_ops:UPLOAD_PACK_ARGS",
                                                    )
                                                    .await?,
                                            )
                                            .await?,
                                    );
                                    all_11.push(text("--no-recurse-submodules"));
                                    all_11.push(remote.clone());
                                    all_11.push(text("--unshallow"));
                                    all_11.extend(world.items(&extra).await?);
                                    all_11
                                }),
                                repo_root.clone(),
                            ])
                            .with("timeout", timeout.clone())
                            .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                            .with("env", env.clone())
                            .with("executable", git.clone()),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_12) = &done_10 {
                        let error_12 = error_12.clone();
                        if takes(
                            world,
                            &error_12,
                            &world.look_up("subprocess:TimeoutExpired").await?,
                        )
                        .await?
                        {
                            done_10 = block(async {
                                return Ok(Flow::Return(Val::Bool(false)));
                            })
                            .await;
                        }
                    }
                    match done_10? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    if equal(
                        world,
                        &world.get(&result, "returncode").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        break;
                    }
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("git fetch --unshallow%s failed: %s"),
                                if world.is_true(&extra).await? {
                                    op(
                                        world,
                                        Op::Add,
                                        &text(" "),
                                        &world
                                            .call(&text(" "), "join", Args::new([extra.clone()]))
                                            .await?,
                                    )
                                    .await?
                                } else {
                                    text("")
                                },
                                item(
                                    world,
                                    &world
                                        .call(
                                            &world.get(&result, "stderr").await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    &slice(world, Val::Int(-500), Val::None, Val::None).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            let end_13 = block(async {
                let mark_unmarked_packs_promisor = world
                    .look_up("hermes_cli.gitlock:mark_unmarked_packs_promisor")
                    .await?;
                world
                    .call(
                        &mark_unmarked_packs_promisor,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.worktree_ops:Path",
                            Args::new([repo_root.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_13 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_7? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_14.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("Deepening shallow repo failed (non-fatal): %s"),
                                e.clone(),
                            ]),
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
        let deepened = Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.worktree_ops:_repo_is_shallow",
                        Args::new([repo_root.clone()]),
                    )
                    .await?,
                )
                .await?),
        );
        if world.is_true(&deepened).await? {
            world.call(&world.look_up("hermes_cli.worktree_ops:logger").await?, "info", Args::new([text("Deepened shallow clone at %s so worktree cleanup can verify push state"), repo_root.clone()])).await?;
        }
        Ok(deepened.clone())
    })
}

/// `hermes_cli.worktree_ops:_worktree_merge_cache_path`
fn worktree_merge_cache_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.worktree_ops:get_hermes_home",
                    Args::default(),
                )
                .await?,
                &text("cache"),
            )
            .await?,
            &text("worktree_merge_verdicts.json"),
        )
        .await
    })
}

/// `hermes_cli.worktree_ops:_load_worktree_merge_cache`
fn load_worktree_merge_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = world
                .call(
                    &call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.worktree_ops:_worktree_merge_cache_path",
                                    Args::default(),
                                )
                                .await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?,
                    "get",
                    Args::new([text("verdicts")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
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
                .is_instance(&entries, &world.name("builtins:dict")?)
                .await?
            {
                {
                    let new_3 = NewDict::default();
                    let mut each_4 = Each::of(
                        world,
                        &world.call(&entries, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let k = part_6;
                        let v = part_7;
                        if !(world.is_instance(&v, &world.name("builtins:bool")?).await?) {
                            continue;
                        }
                        new_3.put(k.clone(), v.clone());
                    }
                    new_3.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.worktree_ops:_save_worktree_merge_cache`
fn save_worktree_merge_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verdicts = locals.take("verdicts");
        let mut done_1 = block(async {
            let items = item(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.call(&verdicts, "items", Args::default()).await?]),
                )
                .await?,
                &slice(
                    world,
                    negative(
                        world,
                        &world
                            .look_up("hermes_cli.worktree_ops:_WORKTREE_MERGE_CACHE_MAX")
                            .await?,
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            call(
                world,
                "hermes_cli.worktree_ops:atomic_json_write",
                Args::new([
                    call(
                        world,
                        "hermes_cli.worktree_ops:_worktree_merge_cache_path",
                        Args::default(),
                    )
                    .await?,
                    {
                        let new_2 = NewDict::default();
                        new_2.put(text("version"), Val::Int(1));
                        new_2.put(
                            text("verdicts"),
                            call(world, "builtins:dict", Args::new([items.clone()])).await?,
                        );
                        new_2.done()
                    },
                ])
                .with("indent", Val::None),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not persist worktree merge cache: %s"),
                                e.clone(),
                            ]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_worktree_commits_all_merged_upstream`
fn worktree_commits_all_merged_upstream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let max_ahead = locals.take("max_ahead");
        let cache = locals.shared("cache");
        let mut done_1 = block(async {
            let base = call(
                world,
                "hermes_cli.worktree_ops:_worktree_merge_base_ref",
                Args::new([worktree_path.clone()]).with("timeout", timeout.clone()),
            )
            .await?;
            if base.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let cache_key = Shared::of(Val::None);
            if !cache.get().is_none() {
                let revs = call(
                    world,
                    "hermes_cli.worktree_ops:_git_out",
                    Args::new([
                        list(vec![
                            text("rev-parse"),
                            {
                                let mut shown_2 = String::new();
                                shown_2 += &shown(world, &base, ' ', "").await?;
                                shown_2.push_str("^{commit}");
                                Val::from(shown_2)
                            },
                            text("HEAD^{commit}"),
                        ]),
                        worktree_path.clone(),
                    ])
                    .with("timeout", timeout.clone()),
                )
                .await?;
                let shas = world
                    .call(
                        &{
                            let first_3 = revs.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        },
                        "split",
                        Args::default(),
                    )
                    .await?;
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([shas.clone()])).await?,
                    &Val::Int(2),
                )
                .await?
                {
                    cache_key.set({
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &item(world, &shas, &Val::Int(0)).await?, ' ', "")
                            .await?;
                        shown_4.push_str("..");
                        shown_4 += &shown(world, &item(world, &shas, &Val::Int(1)).await?, ' ', "")
                            .await?;
                        shown_4.push_str(":");
                        shown_4 += &shown(world, &max_ahead, ' ', "").await?;
                        Val::from(shown_4)
                    });
                    if contains(world, &cache.get(), &cache_key.get()).await? {
                        return Ok(Flow::Return(
                            item(world, &cache.get(), &cache_key.get()).await?,
                        ));
                    }
                }
            }
            let memo = world.closure(
                "hermes_cli.worktree_ops:_worktree_commits_all_merged_upstream.<locals>._memo",
                &[],
                worktree_commits_all_merged_upstream_memo,
                vec![Param {
                    name: "verdict",
                    kind: "",
                    default: None,
                }],
                &[("cache", &cache), ("cache_key", &cache_key)],
            );
            let ahead = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![text("rev-list"), text("--count"), {
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &base, ' ', "").await?;
                        shown_5.push_str("..HEAD");
                        Val::from(shown_5)
                    }]),
                    worktree_path.clone(),
                ])
                .with("timeout", timeout.clone()),
            )
            .await?;
            if ahead.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let count = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_6 = ahead.clone();
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("0")
                    }
                }]),
            )
            .await?;
            if equal(world, &count, &Val::Int(0)).await? {
                return Ok(Flow::Return(
                    world
                        .call(&memo, "__call__", Args::new([Val::Bool(true)]))
                        .await?,
                ));
            }
            if ordered(world, &count, &max_ahead, std::cmp::Ordering::is_gt).await? {
                return Ok(Flow::Return(
                    world
                        .call(&memo, "__call__", Args::new([Val::Bool(false)]))
                        .await?,
                ));
            }
            let [part_8, part_9] = unpack(world, &{
                let first_7 = call(
                    world,
                    "hermes_cli.worktree_ops:workspace_git",
                    Args::new([worktree_path.clone()]),
                )
                .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::tuple([Val::None, Val::None])
                }
            })
            .await?;
            let git = part_8;
            let env = part_9;
            if env.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let cherry = call(
                world,
                "hermes_cli.worktree_ops:_git",
                Args::new([
                    list(vec![text("cherry"), base.clone(), text("HEAD")]),
                    worktree_path.clone(),
                ])
                .with("timeout", timeout.clone())
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("env", env.clone())
                .with("executable", git.clone()),
            )
            .await?;
            if !equal(
                world,
                &world.get(&cherry, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let lines = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&cherry, "stdout").await?,
                            "splitlines",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let ln = thing_12;
                    if !(world
                        .is_true(&world.call(&ln, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_10.push(ln.clone());
                }
                all_10
            });
            return Ok(Flow::Return(
                world
                    .call(
                        &memo,
                        "__call__",
                        Args::new([{
                            let first_17 =
                                call(world, "builtins:bool", Args::new([lines.clone()])).await?;
                            if world.is_true(&first_17).await? {
                                Val::Bool({
                                    let mut found_13 = true;
                                    let mut each_15 = Each::of(world, &lines).await?;
                                    'search_14: while let Some(thing_16) =
                                        each_15.next(world).await?
                                    {
                                        let ln = thing_16;
                                        if !(world
                                            .is_true(
                                                &world
                                                    .call(&ln, "startswith", Args::new([text("-")]))
                                                    .await?,
                                            )
                                            .await?)
                                        {
                                            found_13 = false;
                                            break 'search_14;
                                        }
                                    }
                                    found_13
                                })
                            } else {
                                first_17
                            }
                        }]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_18) = &done_1 {
            let error_18 = error_18.clone();
            if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.worktree_ops:_worktree_commits_all_merged_upstream.<locals>._memo`
fn worktree_commits_all_merged_upstream_memo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verdict = locals.take("verdict");
        let cache = locals.shared("cache");
        let cache_key = locals.shared("cache_key");
        if !cache.get().is_none() && !cache_key.get().is_none() {
            let new_1 = verdict.clone();
            put_item(world, &cache.get(), &cache_key.get(), new_1).await?;
        }
        Ok(verdict.clone())
    })
}

/// `hermes_cli.worktree_ops:_worktree_current_branch`
fn worktree_current_branch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let branch = call(
            world,
            "hermes_cli.worktree_ops:_git_out",
            Args::new([
                list(vec![text("rev-parse"), text("--abbrev-ref"), text("HEAD")]),
                worktree_path.clone(),
            ])
            .with("timeout", timeout.clone()),
        )
        .await?;
        Ok(
            if world.is_true(&branch).await? && (!equal(world, &branch, &text("HEAD")).await?) {
                branch.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.worktree_ops:_worktree_branch_pr_merged`
fn worktree_branch_pr_merged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let cache = locals.take("cache");
        let mut done_1 = block(async {
            let branch = call(
                world,
                "hermes_cli.worktree_ops:_worktree_current_branch",
                Args::new([worktree_path.clone(), timeout.clone()]),
            )
            .await?;
            if branch.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let mut cache_key = Val::None;
            if !cache.is_none() {
                let sha = call(
                    world,
                    "hermes_cli.worktree_ops:_git_out",
                    Args::new([
                        list(vec![text("rev-parse"), text("HEAD")]),
                        worktree_path.clone(),
                    ])
                    .with("timeout", timeout.clone()),
                )
                .await?;
                if world.is_true(&sha).await? {
                    cache_key = {
                        let mut shown_2 = String::new();
                        shown_2.push_str("pr-merged:");
                        shown_2 += &shown(world, &branch, ' ', "").await?;
                        shown_2.push_str(":");
                        shown_2 += &shown(world, &sha, ' ', "").await?;
                        Val::from(shown_2)
                    };
                    if matches!(
                        world
                            .call(&cache, "get", Args::new([cache_key.clone()]))
                            .await?,
                        Val::Bool(true)
                    ) {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                }
            }
            let result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("gh"),
                    text("pr"),
                    text("list"),
                    text("--head"),
                    branch.clone(),
                    text("--state"),
                    text("merged"),
                    text("--json"),
                    text("number"),
                    text("--limit"),
                    text("1"),
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", timeout.clone())
                .with("cwd", worktree_path.clone())
                .with("check", Val::Bool(false)),
            )
            .await?;
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let prs = call(
                world,
                "json:loads",
                Args::new([{
                    let first_3 = world.get(&result, "stdout").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("[]")
                    }
                }]),
            )
            .await?;
            let merged = {
                let first_4 = Val::Bool(
                    world
                        .is_instance(&prs, &world.name("builtins:list")?)
                        .await?,
                );
                if world.is_true(&first_4).await? {
                    call(world, "builtins:bool", Args::new([prs.clone()])).await?
                } else {
                    first_4
                }
            };
            if world.is_true(&merged).await? && !cache.is_none() && !cache_key.is_none() {
                put_item(world, &cache, &cache_key, Val::Bool(true)).await?;
            }
            return Ok(Flow::Return(merged.clone()));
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

/// `hermes_cli.worktree_ops:_fetch_remote_branch_heads`
fn fetch_remote_branch_heads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let timeout = locals.take("timeout");
        let mut done_1 = block(async {
            let [part_3, part_4] = unpack(world, &{
                let first_2 = call(
                    world,
                    "hermes_cli.worktree_ops:workspace_git",
                    Args::new([repo_root.clone()]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::tuple([Val::None, Val::None])
                }
            })
            .await?;
            let git = part_3;
            let env = part_4;
            if env.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let result = call(
                world,
                "hermes_cli.worktree_ops:_git",
                Args::new([
                    list({
                        let mut all_5 = Vec::new();
                        all_5.push(text("ls-remote"));
                        all_5.extend(
                            world
                                .items(
                                    &world
                                        .look_up("hermes_cli.worktree_ops:UPLOAD_PACK_ARGS")
                                        .await?,
                                )
                                .await?,
                        );
                        all_5.push(text("--heads"));
                        all_5.push(text("origin"));
                        all_5
                    }),
                    repo_root.clone(),
                ])
                .with("timeout", timeout.clone())
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("env", env.clone())
                .with("executable", git.clone()),
            )
            .await?;
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let pairs = world
                .iterator(&list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let line = thing_8;
                        all_6.push(
                            world
                                .call(&line, "split", Args::new([text("\t"), Val::Int(1)]))
                                .await?,
                        );
                    }
                    all_6
                }))
                .await?;
            return Ok(Flow::Return({
                let new_9 = NewDict::default();
                let mut each_10 = Each::of(world, &pairs).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let p = thing_11;
                    if !((equal(
                        world,
                        &call(world, "builtins:len", Args::new([p.clone()])).await?,
                        &Val::Int(2),
                    )
                    .await?)
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &item(world, &p, &Val::Int(1)).await?,
                                        "startswith",
                                        Args::new([text("refs/heads/")]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    new_9.put(
                        world
                            .call(
                                &item(
                                    world,
                                    &item(world, &p, &Val::Int(1)).await?,
                                    &slice(
                                        world,
                                        call(
                                            world,
                                            "builtins:len",
                                            Args::new([text("refs/heads/")]),
                                        )
                                        .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        world
                            .call(
                                &item(world, &p, &Val::Int(0)).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                new_9.done()
            }));
        })
        .await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.worktree_ops:_worktree_branch_pushed_exact`
fn worktree_branch_pushed_exact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let remote_heads = locals.take("remote_heads");
        let timeout = locals.take("timeout");
        if !world.is_true(&remote_heads).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let branch = call(
                world,
                "hermes_cli.worktree_ops:_worktree_current_branch",
                Args::new([worktree_path.clone(), timeout.clone()]),
            )
            .await?;
            let remote_sha = if !branch.is_none() {
                world
                    .call(&remote_heads, "get", Args::new([branch.clone()]))
                    .await?
            } else {
                Val::None
            };
            return Ok(Flow::Return({
                let first_2 = call(world, "builtins:bool", Args::new([remote_sha.clone()])).await?;
                if world.is_true(&first_2).await? {
                    Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "hermes_cli.worktree_ops:_git_out",
                                Args::new([
                                    list(vec![text("rev-parse"), text("HEAD")]),
                                    worktree_path.clone(),
                                ])
                                .with("timeout", timeout.clone()),
                            )
                            .await?,
                            &remote_sha,
                        )
                        .await?,
                    )
                } else {
                    first_2
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.worktree_ops:_retained_store`
fn retained_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let path = call(
            world,
            "hermes_cli.worktree_ops:Path",
            Args::new([db_path.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&path, "is_dir", Args::default()).await?)
            .await?
        {
            let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
            let store_exists = world.look_up("persistence_assembly:store_exists").await?;
            return Ok(
                if world
                    .is_true(
                        &world
                            .call(
                                &store_exists,
                                "__call__",
                                Args::new([world
                                    .call(
                                        &profile_scope,
                                        "__call__",
                                        Args::default().with("home", path.clone()),
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    path.clone()
                } else {
                    Val::None
                },
            );
        }
        Ok(
            if world
                .is_true(&world.call(&path, "is_file", Args::default()).await?)
                .await?
            {
                path.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.worktree_ops:_retained_tree_is_live`
fn retained_tree_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let worktree_path = locals.take("worktree_path");
        let pending_only = locals.take("pending_only");
        let store_failures = world
            .look_up("persistence.core.errors:STORE_FAILURES")
            .await?;
        let open_persistence_reader = world
            .look_up("persistence_assembly:open_persistence_reader")
            .await?;
        let path = call(
            world,
            "hermes_cli.worktree_ops:_retained_store",
            Args::new([db_path.clone()]),
        )
        .await?;
        if path.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &open_persistence_reader,
                    "__call__",
                    Args::new([path.clone()]).with("patience_s", Val::Int(2)),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let store = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(
                            &world.get(&store, "maintenance").await?,
                            "retained_tree_is_live",
                            Args::new([worktree_path.clone()])
                                .with("pending_only", pending_only.clone()),
                        )
                        .await?,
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
            if takes(world, &error_5, &store_failures).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("retained worktree session check failed (%s); keeping tree"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_worktree_lock_reason`
fn worktree_lock_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let common = call(
            world,
            "hermes_cli.worktree_ops:_git_out",
            Args::new([
                list(vec![text("rev-parse"), text("--git-common-dir")]),
                repo_root.clone(),
            ])
            .with("timeout", timeout.clone()),
        )
        .await?;
        if !world.is_true(&common).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("not a git repository")]),
                )
                .await?,
            )
            .await);
        }
        let tree = call(
            world,
            "hermes_cli.worktree_ops:Path",
            Args::new([worktree_path.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &tree, &text(".git")).await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let link = world
            .call(
                &op(world, Op::Div, &tree, &text(".git")).await?,
                "read_text",
                Args::default().with("encoding", text("utf-8-sig")),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&link, "startswith", Args::new([text("gitdir:")]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unreadable .git file in ");
                        shown_1 += &shown(world, &tree, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let admin = world
            .call(
                &op(
                    world,
                    Op::Div,
                    &tree,
                    &world
                        .call(
                            &item(
                                world,
                                &link,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([text("gitdir:")]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if !equal(
            world,
            &world.get(&admin, "parent").await?,
            &world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.worktree_ops:Path",
                                Args::new([repo_root.clone()]),
                            )
                            .await?,
                            &common,
                        )
                        .await?,
                        &text("worktrees"),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(Val::tuple([
                Val::Bool(true),
                world
                    .call(
                        &world
                            .call(
                                &op(world, Op::Div, &admin, &text("locked")).await?,
                                "read_text",
                                Args::default()
                                    .with("encoding", text("utf-8-sig"))
                                    .with("errors", text("replace")),
                            )
                            .await?,
                        "strip",
                        Args::new([text(" \t\n\u{b}\u{c}\r")]),
                    )
                    .await?,
            ])));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(true), Val::None])));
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

/// `hermes_cli.worktree_ops:_worktree_lock_is_live`
fn worktree_lock_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let worktree_path = locals.take("worktree_path");
        let timeout = locals.take("timeout");
        let mut found = Val::None;
        let mut reason = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.worktree_ops:_worktree_lock_reason",
                    Args::new([repo_root.clone(), worktree_path.clone(), timeout.clone()]),
                )
                .await?,
            )
            .await?;
            found = part_2;
            reason = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("live")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&found).await? || reason.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(&reason, "startswith", Args::new([text("hermes ")]))
                    .await?,
            )
            .await?)
        {
            return Ok(text("dead"));
        }
        let lock = world
            .call(
                &world
                    .look_up("hermes_cli.worktree_ops:_HERMES_LOCK_RE")
                    .await?,
                "fullmatch",
                Args::new([reason.clone()]),
            )
            .await?;
        if lock.is_none() {
            return Ok(text("live"));
        }
        let [part_5, part_6] =
            unpack(world, &world.call(&lock, "groups", Args::default()).await?).await?;
        let pid = part_5;
        let db_path = part_6;
        if !pid.is_none() {
            if equal(
                world,
                &call(world, "builtins:int", Args::new([pid.clone()])).await?,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?
            {
                return Ok(text("live"));
            }
            let mut done_7 = block(async {
                let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &pid_exists,
                                "__call__",
                                Args::new([
                                    call(world, "builtins:int", Args::new([pid.clone()])).await?
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(text("live")));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async {
                        return Ok(Flow::Return(text("live")));
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !db_path.is_none() {
            return Ok(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.worktree_ops:_retained_tree_is_live",
                            Args::new([db_path.clone(), worktree_path.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    text("live")
                } else {
                    text("dead")
                },
            );
        }
        Ok(if !pid.is_none() {
            text("dead")
        } else {
            text("live")
        })
    })
}

/// `hermes_cli.worktree_ops:prune_tier_hours`
fn prune_tier_hours(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let max_age_hours = locals.take("max_age_hours");
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &name,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.worktree_ops:_AUTO_TREE_PREFIXES")
                                .await?]),
                        )
                        .await?,
                )
                .await?
            {
                max_age_hours.clone()
            } else {
                op(world, Op::Mul, &max_age_hours, &Val::Int(3)).await?
            },
        )
    })
}

/// `hermes_cli.worktree_ops:resumable_pins`
fn resumable_pins(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let pinned_worktrees = world
                .look_up("agent.subagents.resumable:pinned_worktrees")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&pinned_worktrees, "__call__", Args::default())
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
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([text("resumable subagent pins unreadable")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `hermes_cli.worktree_ops:_prune_candidates`
fn prune_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktrees_dir = locals.take("worktrees_dir");
        let max_age_hours = locals.take("max_age_hours");
        let now = locals.take("now");
        let mut pins = locals.take("pins");
        let pin_reason = world
            .look_up("agent.subagents.resumable:pin_reason")
            .await?;
        let kanban_re = call(world, "re:compile", Args::new([text("^t_[0-9a-f]+$")])).await?;
        pins = if pins.is_none() {
            call(
                world,
                "hermes_cli.worktree_ops:resumable_pins",
                Args::default(),
            )
            .await?
        } else {
            pins.clone()
        };
        let candidates = list(vec![]);
        let mut why = Val::None;
        let mut mtime = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&worktrees_dir, "iterdir", Args::default())
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !(world
                .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                .await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &kanban_re,
                                "match",
                                Args::new([world.get(&entry, "name").await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            if world.is_true(&pins).await?
                && world
                    .is_true(&{
                        why = world
                            .call(
                                &pin_reason,
                                "__call__",
                                Args::new([
                                    call(world, "builtins:str", Args::new([entry.clone()])).await?,
                                    pins.clone(),
                                ]),
                            )
                            .await?;
                        why.clone()
                    })
                    .await?
            {
                world
                    .call(
                        &world.look_up("hermes_cli.worktree_ops:logger").await?,
                        "info",
                        Args::new([
                            text("Keeping worktree %s: %s"),
                            world.get(&entry, "name").await?,
                            why.clone(),
                        ]),
                    )
                    .await?;
                continue;
            }
            let tier_hours = call(
                world,
                "hermes_cli.worktree_ops:prune_tier_hours",
                Args::new([world.get(&entry, "name").await?, max_age_hours.clone()]),
            )
            .await?;
            let mut done_3 = block(async {
                mtime = world
                    .get(
                        &world.call(&entry, "stat", Args::default()).await?,
                        "st_mtime",
                    )
                    .await?;
                if ordered(
                    world,
                    &mtime,
                    &op(
                        world,
                        Op::Sub,
                        &now,
                        &op(world, Op::Mul, &tier_hours, &Val::Int(3600)).await?,
                    )
                    .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    return Ok(Flow::Continue);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
            world
                .call(
                    &candidates,
                    "append",
                    Args::new([Val::tuple([
                        entry.clone(),
                        mtime.clone(),
                        Val::Bool(
                            ordered(
                                world,
                                &mtime,
                                &op(
                                    world,
                                    Op::Sub,
                                    &now,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &op(world, Op::Mul, &tier_hours, &Val::Int(3)).await?,
                                        &Val::Int(3600),
                                    )
                                    .await?,
                                )
                                .await?,
                                std::cmp::Ordering::is_le,
                            )
                            .await?,
                        ),
                    ])]),
                )
                .await?;
        }
        Ok(candidates.clone())
    })
}

/// `hermes_cli.worktree_ops:_classify_prune_candidates`
fn classify_prune_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.shared("repo_root");
        let candidates = locals.take("candidates");
        let merge_cache = Shared::of(
            call(
                world,
                "hermes_cli.worktree_ops:_load_worktree_merge_cache",
                Args::default(),
            )
            .await?,
        );
        let cache_size_before = call(world, "builtins:len", Args::new([merge_cache.get()])).await?;
        let cache_lock = Shared::of(call(world, "threading:Lock", Args::default()).await?);
        let remote_heads_memo = Shared::of(NewDict::default().done());
        let remote_heads_lock = Shared::of(call(world, "threading:Lock", Args::default()).await?);
        let get_remote_heads = Shared::of(world.closure(
            "hermes_cli.worktree_ops:_classify_prune_candidates.<locals>._get_remote_heads",
            &[],
            classify_prune_candidates_get_remote_heads,
            vec![],
            &[
                ("_remote_heads_lock", &remote_heads_lock),
                ("_remote_heads_memo", &remote_heads_memo),
                ("repo_root", &repo_root),
            ],
        ));
        let classify = world.closure(
            "hermes_cli.worktree_ops:_classify_prune_candidates.<locals>._classify",
            &[],
            classify_prune_candidates_classify,
            vec![Param {
                name: "item",
                kind: "",
                default: None,
            }],
            &[
                ("_get_remote_heads", &get_remote_heads),
                ("cache_lock", &cache_lock),
                ("merge_cache", &merge_cache),
                ("repo_root", &repo_root),
            ],
        );
        let workers = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        Val::Int(8),
                        {
                            let first_1 = call(world, "os:cpu_count", Args::default()).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::Int(4)
                            }
                        },
                        call(world, "builtins:len", Args::new([candidates.clone()])).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut verdicts = Val::None;
        let mut done_2 = block(async {
            if ordered(world, &workers, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
                let scope_3 = call(
                    world,
                    "concurrent.futures:ThreadPoolExecutor",
                    Args::default()
                        .with("max_workers", workers.clone())
                        .with("thread_name_prefix", text("hermes-wt-prune")),
                )
                .await?;
                let entered_5 = enter(world, &scope_3).await?;
                let done_4 = block(async {
                    let pool = entered_5;
                    verdicts = call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &pool,
                                "map",
                                Args::new([classify.clone(), candidates.clone()]),
                            )
                            .await?]),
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
            } else {
                verdicts = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &candidates).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let c = thing_8;
                        all_6.push(
                            world
                                .call(&classify, "__call__", Args::new([c.clone()]))
                                .await?,
                        );
                    }
                    all_6
                });
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_2 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_9.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("Parallel worktree classification failed (%s); serial"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    verdicts = list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(world, &candidates).await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let c = thing_12;
                            all_10.push(
                                world
                                    .call(&classify, "__call__", Args::new([c.clone()]))
                                    .await?,
                            );
                        }
                        all_10
                    });
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([merge_cache.get()])).await?,
            &cache_size_before,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.worktree_ops:_save_worktree_merge_cache",
                Args::new([merge_cache.get()]),
            )
            .await?;
        }
        Ok(verdicts.clone())
    })
}

/// `hermes_cli.worktree_ops:_classify_prune_candidates.<locals>._get_remote_heads`
fn classify_prune_candidates_get_remote_heads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let remote_heads_lock = locals.shared("_remote_heads_lock");
        let remote_heads_memo = locals.shared("_remote_heads_memo");
        let repo_root = locals.shared("repo_root");
        let scope_1 = remote_heads_lock.get();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !contains(world, &remote_heads_memo.get(), &text("heads")).await? {
                let new_3 = call(
                    world,
                    "hermes_cli.worktree_ops:_fetch_remote_branch_heads",
                    Args::new([repo_root.get()]).with("timeout", Val::Int(10)),
                )
                .await?;
                put_item(world, &remote_heads_memo.get(), &text("heads"), new_3).await?;
            }
            return Ok(Flow::Return(
                item(world, &remote_heads_memo.get(), &text("heads")).await?,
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

/// `hermes_cli.worktree_ops:_classify_prune_candidates.<locals>._classify`
fn classify_prune_candidates_classify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let get_remote_heads = locals.shared("_get_remote_heads");
        let cache_lock = locals.shared("cache_lock");
        let merge_cache = locals.shared("merge_cache");
        let repo_root = locals.shared("repo_root");
        let [part_1, part_2, part_3] = unpack(world, &item_).await?;
        let entry = part_1;
        let mtime = part_2;
        let force = part_3;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.worktree_ops:_worktree_is_dirty",
                    Args::new([
                        call(world, "builtins:str", Args::new([entry.clone()])).await?,
                        repo_root.get(),
                    ])
                    .with("timeout", Val::Int(5)),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                entry.clone(),
                mtime.clone(),
                force.clone(),
                text("dirty"),
                Val::None,
            ]));
        }
        let mut keep_branch = Val::Bool(false);
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.worktree_ops:_worktree_has_unpushed_commits",
                    Args::new([call(world, "builtins:str", Args::new([entry.clone()])).await?])
                        .with("timeout", Val::Int(5)),
                )
                .await?,
            )
            .await?
        {
            let mut snapshot = Val::None;
            let scope_4 = cache_lock.get();
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                snapshot = call(world, "builtins:dict", Args::new([merge_cache.get()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let mut merged = call(
                world,
                "hermes_cli.worktree_ops:_worktree_commits_all_merged_upstream",
                Args::new([call(world, "builtins:str", Args::new([entry.clone()])).await?])
                    .with("timeout", Val::Int(30))
                    .with("cache", snapshot.clone()),
            )
            .await?;
            if !world.is_true(&merged).await? {
                merged = call(
                    world,
                    "hermes_cli.worktree_ops:_worktree_branch_pr_merged",
                    Args::new([call(world, "builtins:str", Args::new([entry.clone()])).await?])
                        .with("timeout", Val::Int(15))
                        .with("cache", snapshot.clone()),
                )
                .await?;
            }
            let scope_6 = cache_lock.get();
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                world
                    .call(&merge_cache.get(), "update", Args::new([snapshot.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !world.is_true(&merged).await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.worktree_ops:_worktree_branch_pushed_exact",
                            Args::new([
                                call(world, "builtins:str", Args::new([entry.clone()])).await?,
                                world
                                    .call(&get_remote_heads.get(), "__call__", Args::default())
                                    .await?,
                            ])
                            .with("timeout", Val::Int(10)),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Val::tuple([
                    entry.clone(),
                    mtime.clone(),
                    force.clone(),
                    text("unpushed"),
                    Val::None,
                ]));
            }
            keep_branch = Val::Bool(!world.is_true(&merged).await?);
        }
        let lock_state = call(
            world,
            "hermes_cli.worktree_ops:_worktree_lock_is_live",
            Args::new([
                repo_root.get(),
                call(world, "builtins:str", Args::new([entry.clone()])).await?,
            ])
            .with("timeout", Val::Int(5)),
        )
        .await?;
        if equal(world, &lock_state, &text("live")).await? {
            return Ok(Val::tuple([
                entry.clone(),
                mtime.clone(),
                force.clone(),
                text("locked-live"),
                Val::None,
            ]));
        }
        Ok(Val::tuple([
            entry.clone(),
            mtime.clone(),
            force.clone(),
            if world.is_true(&keep_branch).await? {
                text("reap-keep-branch")
            } else {
                text("reap")
            },
            lock_state.clone(),
        ]))
    })
}

/// `hermes_cli.worktree_ops:removal_blocked`
fn removal_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let removal_blocker = world
            .look_up("hermes_cli.worktree_retention:removal_blocker")
            .await?;
        world
            .call(&removal_blocker, "__call__", Args::new([path.clone()]))
            .await
    })
}

/// `hermes_cli.worktree_ops:_reap_prune_verdicts`
fn reap_prune_verdicts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let verdicts = locals.take("verdicts");
        let stale_work_cutoff = locals.take("stale_work_cutoff");
        let preserved_stale = list(vec![]);
        let kept_branches = call(world, "builtins:set", Args::default()).await?;
        let mut pinned = Val::None;
        let mut branch = Val::None;
        let mut remove_result = Val::None;
        let mut guarded = Val::None;
        let mut git = Val::None;
        let mut env = Val::None;
        let mut e = Val::None;
        let mut each_1 = Each::of(world, &verdicts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6, part_7] = unpack(world, &thing_2).await?;
            let entry = part_3;
            let mtime = part_4;
            let force = part_5;
            let verdict = part_6;
            let lock_state = part_7;
            let reason = world
                .call(
                    &world
                        .look_up("hermes_cli.worktree_ops:_PRESERVE_REASONS")
                        .await?,
                    "get",
                    Args::new([verdict.clone()]),
                )
                .await?;
            if world.is_true(&reason).await? {
                if ordered(world, &mtime, &stale_work_cutoff, std::cmp::Ordering::is_le).await? {
                    world
                        .call(
                            &preserved_stale,
                            "append",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8 +=
                                    &shown(world, &world.get(&entry, "name").await?, ' ', "")
                                        .await?;
                                shown_8.push_str(" (");
                                shown_8 += &shown(world, &reason, ' ', "").await?;
                                shown_8.push_str(")");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                }
                continue;
            }
            if equal(world, &verdict, &text("locked-live")).await? {
                world
                    .call(
                        &world.look_up("hermes_cli.worktree_ops:logger").await?,
                        "debug",
                        Args::new([
                            text("Skipping live-locked worktree: %s"),
                            world.get(&entry, "name").await?,
                        ]),
                    )
                    .await?;
                continue;
            }
            let blocked = call(
                world,
                "hermes_cli.worktree_ops:removal_blocked",
                Args::new([call(world, "builtins:str", Args::new([entry.clone()])).await?]),
            )
            .await?;
            if world.is_true(&blocked).await? {
                world
                    .call(
                        &preserved_stale,
                        "append",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9 +=
                                &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
                            shown_9.push_str(" (");
                            shown_9 +=
                                &shown(world, &item(world, &blocked, &Val::Int(1)).await?, ' ', "")
                                    .await?;
                            shown_9.push_str(")");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
                continue;
            }
            let pinned_now = world
                .look_up("hermes_cli.worktree_sweep:pinned_now")
                .await?;
            if world
                .is_true(&{
                    pinned = world
                        .call(
                            &pinned_now,
                            "__call__",
                            Args::new([
                                call(world, "builtins:str", Args::new([entry.clone()])).await?
                            ]),
                        )
                        .await?;
                    pinned.clone()
                })
                .await?
            {
                world
                    .call(
                        &world.look_up("hermes_cli.worktree_ops:logger").await?,
                        "info",
                        Args::new([
                            text("Keeping worktree %s: %s"),
                            world.get(&entry, "name").await?,
                            pinned.clone(),
                        ]),
                    )
                    .await?;
                continue;
            }
            if equal(world, &lock_state, &text("dead")).await? {
                call(
                    world,
                    "hermes_cli.worktree_ops:_git_quiet",
                    Args::new([
                        list(vec![
                            text("worktree"),
                            text("unlock"),
                            call(world, "builtins:str", Args::new([entry.clone()])).await?,
                        ]),
                        repo_root.clone(),
                    ])
                    .with("log", {
                        let mut shown_10 = String::new();
                        shown_10.push_str("Failed to unlock dead worktree ");
                        shown_10 +=
                            &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
                        Val::from(shown_10)
                    }),
                )
                .await?;
            }
            let mut done_11 = block(async {
                branch = world
                    .call(
                        &world
                            .get(
                                &call(
                                    world,
                                    "hermes_cli.worktree_ops:_git",
                                    Args::new([
                                        list(vec![text("branch"), text("--show-current")]),
                                        call(world, "builtins:str", Args::new([entry.clone()]))
                                            .await?,
                                    ])
                                    .with("timeout", Val::Int(5)),
                                )
                                .await?,
                                "stdout",
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                remove_result = call(
                    world,
                    "hermes_cli.worktree_ops:_git",
                    Args::new([
                        list(vec![
                            text("worktree"),
                            text("remove"),
                            call(world, "builtins:str", Args::new([entry.clone()])).await?,
                            text("--force"),
                        ]),
                        repo_root.clone(),
                    ])
                    .with("timeout", Val::Int(15)),
                )
                .await?;
                if !equal(
                    world,
                    &world.get(&remove_result, "returncode").await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([
                                text("Failed to remove worktree %s: %s"),
                                world.get(&entry, "name").await?,
                                world
                                    .call(
                                        &world.get(&remove_result, "stderr").await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Continue);
                }
                if world.is_true(&branch).await?
                    && (equal(world, &verdict, &text("reap-keep-branch")).await?)
                {
                    world
                        .call(&kept_branches, "add", Args::new([branch.clone()]))
                        .await?;
                } else if world.is_true(&branch).await?
                    && (!{
                        guarded = call(
                            world,
                            "hermes_cli.worktree_ops:workspace_git",
                            Args::new([repo_root.clone()]),
                        )
                        .await?;
                        guarded.clone()
                    }
                    .is_none())
                {
                    let [part_12, part_13] = unpack(world, &guarded).await?;
                    git = part_12;
                    env = part_13;
                    call(
                        world,
                        "hermes_cli.worktree_ops:_git",
                        Args::new([
                            list(vec![text("branch"), text("-D"), branch.clone()]),
                            repo_root.clone(),
                        ])
                        .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                        .with("env", env.clone())
                        .with("executable", git.clone()),
                    )
                    .await?;
                }
                world
                    .call(
                        &world.look_up("hermes_cli.worktree_ops:logger").await?,
                        "debug",
                        Args::new([
                            text("Pruned stale worktree: %s (force=%s)"),
                            world.get(&entry, "name").await?,
                            force.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_11 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_14.clone());
                    done_11 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.worktree_ops:logger").await?,
                                "debug",
                                Args::new([
                                    text("Failed to prune worktree %s: %s"),
                                    world.get(&entry, "name").await?,
                                    e.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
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
        }
        Ok(Val::tuple([preserved_stale.clone(), kept_branches.clone()]))
    })
}

/// `hermes_cli.worktree_ops:_prune_stale_worktrees`
fn prune_stale_worktrees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let max_age_hours = locals.take("max_age_hours");
        let done_1 = block(async {
            call(
                world,
                "hermes_cli.worktree_ops:_prune_stale_worktree_trees",
                Args::new([repo_root.clone(), max_age_hours.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "hermes_cli.worktree_ops:_reclaim_orphan_install_states",
                Args::default(),
            )
            .await?;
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

/// `hermes_cli.worktree_ops:_reclaim_orphan_install_states`
fn reclaim_orphan_install_states(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let installs_root = world.look_up("pm.environments:installs_root").await?;
            let collect_orphan_install_states = world
                .look_up("pm.install_states:collect_orphan_install_states")
                .await?;
            let reclaimed = world
                .call(
                    &collect_orphan_install_states,
                    "__call__",
                    Args::new([world
                        .call(&installs_root, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            if world.is_true(&reclaimed).await? {
                world
                    .call(
                        &world.look_up("hermes_cli.worktree_ops:logger").await?,
                        "info",
                        Args::new([
                            text("Reclaimed %d dependency state dir(s) of deleted checkouts"),
                            call(world, "builtins:len", Args::new([reclaimed.clone()])).await?,
                        ]),
                    )
                    .await?;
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
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([text("Orphan install-state reclaim failed")])
                                .with("exc_info", error_2.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_prune_stale_worktree_trees`
fn prune_stale_worktree_trees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let max_age_hours = locals.take("max_age_hours");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.worktree_ops:_git_argv0_unusable",
                    Args::new([list(vec![text("git")])]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let worktrees_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.worktree_ops:Path",
                Args::new([repo_root.clone()]),
            )
            .await?,
            &text(".worktrees"),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&worktrees_dir, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.worktree_ops:_prune_orphaned_branches",
                Args::new([repo_root.clone()]).with("max_age_hours", max_age_hours.clone()),
            )
            .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.worktree_ops:_repo_is_shallow",
                    Args::new([repo_root.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.worktree_ops:_deepen_shallow_repo",
                Args::new([repo_root.clone()]),
            )
            .await?;
        }
        let worktree_sweep = world.look_up("hermes_cli.worktree_sweep").await?;
        let settings = world
            .call(&worktree_sweep, "sweep_settings", Args::default())
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &worktree_sweep,
                        "classic_mode",
                        Args::new([settings.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &worktree_sweep,
                    "run_sweep",
                    Args::new([repo_root.clone(), max_age_hours.clone(), settings.clone()]),
                )
                .await?;
            call(
                world,
                "hermes_cli.worktree_ops:_warn_worktree_footprint",
                Args::new([repo_root.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let now = call(world, "time:time", Args::default()).await?;
        let candidates = call(
            world,
            "hermes_cli.worktree_ops:_prune_candidates",
            Args::new([worktrees_dir.clone(), max_age_hours.clone(), now.clone()]),
        )
        .await?;
        if !world.is_true(&candidates).await? {
            call(
                world,
                "hermes_cli.worktree_ops:_prune_orphaned_branches",
                Args::new([repo_root.clone()]).with("max_age_hours", max_age_hours.clone()),
            )
            .await?;
            return Ok(Val::None);
        }
        let verdicts = call(
            world,
            "hermes_cli.worktree_ops:_classify_prune_candidates",
            Args::new([repo_root.clone(), candidates.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.worktree_ops:_reap_prune_verdicts",
                Args::new([
                    repo_root.clone(),
                    verdicts.clone(),
                    op(
                        world,
                        Op::Sub,
                        &now,
                        &op(
                            world,
                            Op::Mul,
                            &op(world, Op::Mul, &Val::Int(7), &Val::Int(24)).await?,
                            &Val::Int(3600),
                        )
                        .await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        let preserved_stale = part_1;
        let kept_branches = part_2;
        if world.is_true(&preserved_stale).await? {
            world.call(&world.look_up("hermes_cli.worktree_ops:logger").await?, "warning", Args::new([text("Preserving %d worktree(s) older than 7 days with unmerged work (run `hermes worktree prune` to review and reclaim): %s"), call(world, "builtins:len", Args::new([preserved_stale.clone()])).await?, world.call(&text(", "), "join", Args::new([call(world, "builtins:sorted", Args::new([preserved_stale.clone()])).await?])).await?])).await?;
        }
        call(
            world,
            "hermes_cli.worktree_ops:_prune_orphaned_branches",
            Args::new([repo_root.clone()])
                .with("protect", kept_branches.clone())
                .with("max_age_hours", max_age_hours.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.worktree_ops:_warn_worktree_footprint",
            Args::new([repo_root.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_warn_worktree_footprint`
fn warn_worktree_footprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let mut done_1 = block(async {
let worktrees_summary = world.look_up("hermes_cli.worktree_gc:worktrees_summary").await?;
let [part_2, part_3] = unpack(world, &world.call(&worktrees_summary, "__call__", Args::new([repo_root.clone()]).with("size_below_count", Val::Int(10))).await?).await?;
let count = part_2;
let size_mb = part_3;
if (ordered(world, &count, &Val::Int(10), std::cmp::Ordering::is_ge).await?) || (ordered(world, &{ let first_5 = size_mb.clone();
if world.is_true(&first_5).await? { first_5 } else { Val::Int(0) } }, &Val::Int(5120), std::cmp::Ordering::is_ge).await?) {
let size_txt = if world.is_true(&size_mb).await? { { let mut shown_4 = String::new();
shown_4.push_str(" (");
shown_4 += &shown(world, &op(world, Op::Div, &size_mb, &Val::Int(1024)).await?, ' ', ".1f").await?;
shown_4.push_str("GB)");
Val::from(shown_4) } } else { text("") };
world.call(&world.look_up("hermes_cli.worktree_ops:logger").await?, "warning", Args::new([text(".worktrees/ holds %d tree(s)%s — run `hermes worktree list` to audit and `hermes worktree prune` to reclaim safely."), count.clone(), size_txt.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([text("worktree summary failed")])
                                .with("exc_info", error_6.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_ops:_branch_owners`
fn branch_owners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let mut listing = Val::None;
        let mut done_1 = block(async {
            listing = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![
                        text("config"),
                        text("--get-regexp"),
                        text("^branch\\..*\\.hermes-(session|home)$"),
                    ]),
                    repo_root.clone(),
                ]),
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
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let fields = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_5 = listing.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "splitlines",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let [part_6, part_7, part_8] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text(" ")]))
                    .await?,
            )
            .await?;
            let key = part_6;
            let mut _unused = part_7;
            let value = part_8;
            let [part_9, part_10, part_11] = unpack(
                world,
                &world
                    .call(
                        &item(
                            world,
                            &key,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([text("branch.")])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "rpartition",
                        Args::new([text(".")]),
                    )
                    .await?,
            )
            .await?;
            let name = part_9;
            _unused = part_10;
            let var = part_11;
            let new_12 = world.call(&value, "strip", Args::default()).await?;
            put_item(
                world,
                &world
                    .call(
                        &fields,
                        "setdefault",
                        Args::new([name.clone(), NewDict::default().done()]),
                    )
                    .await?,
                &world.call(&var, "lower", Args::default()).await?,
                new_12,
            )
            .await?;
        }
        Ok({
            let new_13 = NewDict::default();
            let mut each_14 =
                Each::of(world, &world.call(&fields, "items", Args::default()).await?).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let [part_16, part_17] = unpack(world, &thing_15).await?;
                let name_2 = part_16;
                let f = part_17;
                if !(world.is_true(&name_2).await?
                    && world
                        .is_true(
                            &world
                                .call(&f, "get", Args::new([text("hermes-session")]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_13.put(
                    name_2.clone(),
                    Val::tuple([
                        item(world, &f, &text("hermes-session")).await?,
                        world
                            .call(&f, "get", Args::new([text("hermes-home"), text("")]))
                            .await?,
                    ]),
                );
            }
            new_13.done()
        })
    })
}

/// `hermes_cli.worktree_ops:_owner_archived`
fn owner_archived(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owners = locals.take("owners");
        let store_failures = world
            .look_up("persistence.core.errors:STORE_FAILURES")
            .await?;
        let open_persistence_reader = world
            .look_up("persistence_assembly:open_persistence_reader")
            .await?;
        let by_home = NewDict::default().done();
        let mut branch = Val::None;
        let mut session_id = Val::None;
        let mut home = Val::None;
        let mut each_1 =
            Each::of(world, &world.call(&owners, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            branch = part_3;
            let [part_5, part_6] = unpack(world, &part_4).await?;
            session_id = part_5;
            home = part_6;
            world
                .call(
                    &world
                        .call(
                            &by_home,
                            "setdefault",
                            Args::new([
                                {
                                    let first_7 = home.clone();
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([call(
                                                world,
                                                "hermes_cli.worktree_ops:get_hermes_home",
                                                Args::default(),
                                            )
                                            .await?]),
                                        )
                                        .await?
                                    }
                                },
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([Val::tuple([branch.clone(), session_id.clone()])]),
                )
                .await?;
        }
        let archived = NewDict::default().done();
        let mut store = Val::None;
        let mut record = Val::None;
        let mut each_8 = Each::of(
            world,
            &world.call(&by_home, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            home = part_10;
            let rows = part_11;
            let mut done_12 = block(async {
                let scope_13 = world
                    .call(
                        &open_persistence_reader,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.worktree_ops:Path",
                            Args::new([home.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                let entered_15 = enter(world, &scope_13).await?;
                let done_14 = block(async {
                    store = entered_15;
                    let mut each_16 = Each::of(world, &rows).await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let [part_18, part_19] = unpack(world, &thing_17).await?;
                        branch = part_18;
                        session_id = part_19;
                        record = world
                            .call(
                                &world.get(&store, "sessions").await?,
                                "get",
                                Args::new([session_id.clone()]),
                            )
                            .await?;
                        if !record.is_none() {
                            put_item(
                                world,
                                &archived,
                                &branch,
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world.get(&record, "archived").await?]),
                                )
                                .await?,
                            )
                            .await?;
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_13, done_14).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_20) = &done_12 {
                let error_20 = error_20.clone();
                if takes(
                    world,
                    &error_20,
                    &Val::tuple({
                        let mut all_21 = Vec::new();
                        all_21.extend(world.items(&store_failures).await?);
                        all_21.push(world.name("builtins:OSError")?);
                        all_21.push(world.name("builtins:ValueError")?);
                        all_21
                    }),
                )
                .await?
                {
                    done_12 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.worktree_ops:logger").await?,
                                "debug",
                                Args::new([
                                    text("session store under %s unreadable; keeping its branches"),
                                    home.clone(),
                                ])
                                .with("exc_info", error_20.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(archived.clone())
    })
}

/// `hermes_cli.worktree_ops:_branch_tip_dates`
fn branch_tip_dates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let mut refs = Val::None;
        let mut common_dir = Val::None;
        let mut done_1 = block(async {
            refs = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![
                        text("for-each-ref"),
                        text("--format=%(refname:short)%09%(committerdate:unix)"),
                        text("refs/heads"),
                    ]),
                    repo_root.clone(),
                ]),
            )
            .await?;
            common_dir = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![
                        text("rev-parse"),
                        text("--path-format=absolute"),
                        text("--git-common-dir"),
                    ]),
                    repo_root.clone(),
                ]),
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
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&refs).await? || !world.is_true(&common_dir).await? {
            return Ok(NewDict::default().done());
        }
        let dates = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &world.call(&refs, "split", Args::new([text("\n")])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text("\t")]))
                    .await?,
            )
            .await?;
            let mut name = part_5;
            let _unused = part_6;
            let mut stamp = part_7;
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([
                    world.call(&name, "strip", Args::default()).await?,
                    world.call(&stamp, "strip", Args::default()).await?,
                ]),
            )
            .await?;
            name = part_8;
            stamp = part_9;
            if !world.is_true(&name).await?
                || !(world
                    .is_true(&world.call(&stamp, "isdigit", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            let mut done_10 = block(async {
                put_item(
                    world,
                    &dates,
                    &name,
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            call(world, "builtins:int", Args::new([stamp.clone()])).await?,
                            world
                                .get(
                                    &world
                                        .call(
                                            &op(
                                                world,
                                                Op::Div,
                                                &op(
                                                    world,
                                                    Op::Div,
                                                    &op(
                                                        world,
                                                        Op::Div,
                                                        &op(
                                                            world,
                                                            Op::Div,
                                                            &call(
                                                                world,
                                                                "hermes_cli.worktree_ops:Path",
                                                                Args::new([common_dir.clone()]),
                                                            )
                                                            .await?,
                                                            &text("logs"),
                                                        )
                                                        .await?,
                                                        &text("refs"),
                                                    )
                                                    .await?,
                                                    &text("heads"),
                                                )
                                                .await?,
                                                &name,
                                            )
                                            .await?,
                                            "stat",
                                            Args::default(),
                                        )
                                        .await?,
                                    "st_mtime",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    done_10 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(dates.clone())
    })
}

/// `hermes_cli.worktree_ops:_stale_orphans`
fn stale_orphans(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let orphaned = locals.take("orphaned");
        let max_age_hours = locals.take("max_age_hours");
        let owners = call(
            world,
            "hermes_cli.worktree_ops:_branch_owners",
            Args::new([repo_root.clone()]),
        )
        .await?;
        let archived = call(
            world,
            "hermes_cli.worktree_ops:_owner_archived",
            Args::new([{
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(world, &orphaned).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let b = thing_3;
                    if !(contains(world, &owners, &b).await?) {
                        continue;
                    }
                    new_1.put(b.clone(), item(world, &owners, &b).await?);
                }
                new_1.done()
            }]),
        )
        .await?;
        let ages = call(
            world,
            "hermes_cli.worktree_ops:_branch_tip_dates",
            Args::new([repo_root.clone()]),
        )
        .await?;
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(world, Op::Mul, &max_age_hours, &Val::Int(3600)).await?,
        )
        .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &orphaned).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let b = thing_6;
                if !(world
                    .is_true(&if contains(world, &owners, &b).await? {
                        Val::Bool(matches!(
                            world.call(&archived, "get", Args::new([b.clone()])).await?,
                            Val::Bool(true)
                        ))
                    } else {
                        Val::Bool(
                            ordered(
                                world,
                                &world
                                    .call(
                                        &ages,
                                        "get",
                                        Args::new([
                                            b.clone(),
                                            call(world, "builtins:float", Args::new([text("inf")]))
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                &cutoff,
                                std::cmp::Ordering::is_le,
                            )
                            .await?,
                        )
                    })
                    .await?)
                {
                    continue;
                }
                all_4.push(b.clone());
            }
            all_4
        }))
    })
}

/// `hermes_cli.worktree_ops:_holding_unique_commits`
fn holding_unique_commits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let branches = locals.take("branches");
        let held = call(world, "builtins:set", Args::new([branches.clone()])).await?;
        let mut done_1 = block(async {
            let exclusions = list(vec![text("--remotes")]);
            let trunk = call(
                world,
                "hermes_cli.worktree_ops:_worktree_local_trunk",
                Args::new([repo_root.clone()]),
            )
            .await?;
            if world.is_true(&trunk).await? {
                world
                    .call(&exclusions, "append", Args::new([trunk.clone()]))
                    .await?;
            }
            let mut each_2 = Each::of(world, &branches).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let branch = thing_3;
                let out = call(
                    world,
                    "hermes_cli.worktree_ops:_git_out",
                    Args::new([
                        list({
                            let mut all_4 = Vec::new();
                            all_4.push(text("rev-list"));
                            all_4.push(text("--max-count=1"));
                            all_4.push({
                                let mut shown_5 = String::new();
                                shown_5.push_str("refs/heads/");
                                shown_5 += &shown(world, &branch, ' ', "").await?;
                                Val::from(shown_5)
                            });
                            all_4.push(text("--not"));
                            all_4.extend(world.items(&exclusions).await?);
                            all_4
                        }),
                        repo_root.clone(),
                    ])
                    .with("timeout", Val::Int(15)),
                )
                .await?;
                if equal(world, &out, &text("")).await? {
                    world
                        .call(&held, "discard", Args::new([branch.clone()]))
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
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
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.worktree_ops:logger").await?,
                            "debug",
                            Args::new([text(
                                "orphan branch reachability check failed; keeping the rest",
                            )])
                            .with("exc_info", error_6.clone()),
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
        Ok(held.clone())
    })
}

/// `hermes_cli.worktree_ops:_prune_orphaned_branches`
fn prune_orphaned_branches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let protect = locals.take("protect");
        let max_age_hours = locals.take("max_age_hours");
        let mut all_branches = Val::None;
        let mut done_1 = block(async {
            let listing = call(
                world,
                "hermes_cli.worktree_ops:_git_out",
                Args::new([
                    list(vec![text("branch"), text("--format=%(refname:short)")]),
                    repo_root.clone(),
                ]),
            )
            .await?;
            if listing.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            all_branches = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&listing, "split", Args::new([text("\n")]))
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let b = thing_4;
                    if !(world
                        .is_true(&world.call(&b, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(world.call(&b, "strip", Args::default()).await?);
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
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
        let active_branches = call(world, "builtins:set", Args::default()).await?;
        let mut done_6 = block(async {
            let wt_result = call(
                world,
                "hermes_cli.worktree_ops:_git",
                Args::new([
                    list(vec![text("worktree"), text("list"), text("--porcelain")]),
                    repo_root.clone(),
                ]),
            )
            .await?;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&wt_result, "stdout").await?,
                        "split",
                        Args::new([text("\n")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let line = thing_8;
                if world
                    .is_true(
                        &world
                            .call(&line, "startswith", Args::new([text("branch refs/heads/")]))
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &active_branches,
                            "add",
                            Args::new([world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &line,
                                                "split",
                                                Args::new([
                                                    text("branch refs/heads/"),
                                                    Val::Int(1),
                                                ]),
                                            )
                                            .await?,
                                        &Val::Int(-1),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_6 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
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
        let mut done_10 = block(async {
            let current = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "hermes_cli.worktree_ops:_git",
                                Args::new([
                                    list(vec![text("branch"), text("--show-current")]),
                                    repo_root.clone(),
                                ])
                                .with("timeout", Val::Int(5)),
                            )
                            .await?,
                            "stdout",
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&current).await? {
                world
                    .call(&active_branches, "add", Args::new([current.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_10 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&active_branches, "add", Args::new([text("main")]))
            .await?;
        let orphaned = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &all_branches).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let b = thing_14;
                if !((!contains(world, &active_branches, &b).await?)
                    && (!contains(
                        world,
                        &{
                            let first_15 = protect.clone();
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                Val::tuple([])
                            }
                        },
                        &b,
                    )
                    .await?)
                    && (world
                        .is_true(
                            &world
                                .call(&b, "startswith", Args::new([text("hermes/hermes-")]))
                                .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &world
                                    .call(&b, "startswith", Args::new([text("pr-")]))
                                    .await?,
                            )
                            .await?))
                {
                    continue;
                }
                all_12.push(b.clone());
            }
            all_12
        });
        if !world.is_true(&orphaned).await? {
            return Ok(Val::None);
        }
        let stale = call(
            world,
            "hermes_cli.worktree_ops:_stale_orphans",
            Args::new([repo_root.clone(), orphaned.clone(), max_age_hours.clone()]),
        )
        .await?;
        let kept = call(
            world,
            "hermes_cli.worktree_ops:_holding_unique_commits",
            Args::new([repo_root.clone(), stale.clone()]),
        )
        .await?;
        if world.is_true(&kept).await? {
            world
                .call(
                    &world.look_up("hermes_cli.worktree_ops:logger").await?,
                    "debug",
                    Args::new([
                        text(
                            "Keeping %d orphaned branch(es) holding commits no remote or trunk has",
                        ),
                        call(world, "builtins:len", Args::new([kept.clone()])).await?,
                    ]),
                )
                .await?;
        }
        let reapable = list({
            let mut all_16 = Vec::new();
            let mut each_17 = Each::of(world, &stale).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let b = thing_18;
                if !(!contains(world, &kept, &b).await?) {
                    continue;
                }
                all_16.push(b.clone());
            }
            all_16
        });
        let [part_20, part_21] = unpack(world, &{
            let first_19 = if world.is_true(&reapable).await? {
                call(
                    world,
                    "hermes_cli.worktree_ops:workspace_git",
                    Args::new([repo_root.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&first_19).await? {
                first_19
            } else {
                Val::tuple([Val::None, Val::None])
            }
        })
        .await?;
        let git = part_20;
        let env = part_21;
        if env.is_none() {
            return Ok(Val::None);
        }
        let mut each_22 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([reapable.clone()])).await?,
                    Val::Int(50),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_23) = each_22.next(world).await? {
            let i = thing_23;
            call(
                world,
                "hermes_cli.worktree_ops:_git_quiet",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &list(vec![text("branch"), text("-D")]),
                        &item(
                            world,
                            &reapable,
                            &slice(
                                world,
                                i.clone(),
                                op(world, Op::Add, &i, &Val::Int(50)).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?,
                    repo_root.clone(),
                ])
                .with("timeout", Val::Int(30))
                .with("log", text("Failed to prune orphaned branches"))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("env", env.clone())
                .with("executable", git.clone()),
            )
            .await?;
        }
        if world.is_true(&reapable).await? {
            world
                .call(
                    &world.look_up("hermes_cli.worktree_ops:logger").await?,
                    "debug",
                    Args::new([
                        text("Pruned %d orphaned branch(es)"),
                        call(world, "builtins:len", Args::new([reapable.clone()])).await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.worktree_ops:_git", git),
    code!("hermes_cli.worktree_ops:_git_out", git_out),
    code!("hermes_cli.worktree_ops:_git_quiet", git_quiet),
    code!(
        "hermes_cli.worktree_ops:_worktreeinclude_entries",
        worktreeinclude_entries
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_local_trunk",
        worktree_local_trunk
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_merge_base_ref",
        worktree_merge_base_ref
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_has_unpushed_commits",
        worktree_has_unpushed_commits
    ),
    code!(
        "hermes_cli.worktree_ops:_include_symlink_paths",
        include_symlink_paths
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_is_dirty",
        worktree_is_dirty
    ),
    code!("hermes_cli.worktree_ops:_repo_is_shallow", repo_is_shallow),
    code!(
        "hermes_cli.worktree_ops:_deepen_shallow_repo",
        deepen_shallow_repo
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_merge_cache_path",
        worktree_merge_cache_path
    ),
    code!(
        "hermes_cli.worktree_ops:_load_worktree_merge_cache",
        load_worktree_merge_cache
    ),
    code!(
        "hermes_cli.worktree_ops:_save_worktree_merge_cache",
        save_worktree_merge_cache
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_commits_all_merged_upstream",
        worktree_commits_all_merged_upstream
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_current_branch",
        worktree_current_branch
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_branch_pr_merged",
        worktree_branch_pr_merged
    ),
    code!(
        "hermes_cli.worktree_ops:_fetch_remote_branch_heads",
        fetch_remote_branch_heads
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_branch_pushed_exact",
        worktree_branch_pushed_exact
    ),
    code!("hermes_cli.worktree_ops:_retained_store", retained_store),
    code!(
        "hermes_cli.worktree_ops:_retained_tree_is_live",
        retained_tree_is_live
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_lock_reason",
        worktree_lock_reason
    ),
    code!(
        "hermes_cli.worktree_ops:_worktree_lock_is_live",
        worktree_lock_is_live
    ),
    code!("hermes_cli.worktree_ops:prune_tier_hours", prune_tier_hours),
    code!("hermes_cli.worktree_ops:resumable_pins", resumable_pins),
    code!(
        "hermes_cli.worktree_ops:_prune_candidates",
        prune_candidates
    ),
    code!(
        "hermes_cli.worktree_ops:_classify_prune_candidates",
        classify_prune_candidates
    ),
    code!("hermes_cli.worktree_ops:removal_blocked", removal_blocked),
    code!(
        "hermes_cli.worktree_ops:_reap_prune_verdicts",
        reap_prune_verdicts
    ),
    code!(
        "hermes_cli.worktree_ops:_prune_stale_worktrees",
        prune_stale_worktrees
    ),
    code!(
        "hermes_cli.worktree_ops:_reclaim_orphan_install_states",
        reclaim_orphan_install_states
    ),
    code!(
        "hermes_cli.worktree_ops:_prune_stale_worktree_trees",
        prune_stale_worktree_trees
    ),
    code!(
        "hermes_cli.worktree_ops:_warn_worktree_footprint",
        warn_worktree_footprint
    ),
    code!("hermes_cli.worktree_ops:_branch_owners", branch_owners),
    code!("hermes_cli.worktree_ops:_owner_archived", owner_archived),
    code!(
        "hermes_cli.worktree_ops:_branch_tip_dates",
        branch_tip_dates
    ),
    code!("hermes_cli.worktree_ops:_stale_orphans", stale_orphans),
    code!(
        "hermes_cli.worktree_ops:_holding_unique_commits",
        holding_unique_commits
    ),
    code!(
        "hermes_cli.worktree_ops:_prune_orphaned_branches",
        prune_orphaned_branches
    ),
];
