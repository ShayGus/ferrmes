//! `hermes_cli.worktree_retention` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_retention:_env`
fn env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt = locals.take("wt");
        let archive_env = world.look_up("hermes_cli.worktree_archive:_env").await?;
        let with_env = world
            .look_up("hermes_cli.worktree_archive:with_env")
            .await?;
        world
            .call(
                &with_env,
                "__call__",
                Args::new([world
                    .call(&archive_env, "__call__", Args::new([wt.clone()]))
                    .await?])
                .with("GIT_OPTIONAL_LOCKS", text("0")),
            )
            .await
    })
}

/// `hermes_cli.worktree_retention:_git`
fn git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let wt = locals.take("wt");
        let env = locals.take("env");
        let timeout = locals.take("timeout");
        let ok_ = world.look_up("hermes_cli.worktree_archive:_ok").await?;
        world
            .call(
                &ok_,
                "__call__",
                Args::new([args_.clone(), wt.clone(), env.clone()])
                    .with("timeout", timeout.clone()),
            )
            .await
    })
}

/// `hermes_cli.worktree_retention:_walk`
fn walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scan = locals.take("scan");
        let wt = locals.take("wt");
        let rel_dir = locals.take("rel_dir");
        let is_junction = world.look_up("pm.filesystem:is_junction").await?;
        let stack = list(vec![rel_dir.clone()]);
        let mut entries = Val::None;
        let mut exc = Val::None;
        let mut entry = Val::None;
        while world.is_true(&stack).await?
            && !(world.is_true(&world.get(&scan, "blind").await?).await?)
        {
            let rel = world.call(&stack, "pop", Args::default()).await?;
            let mut done_1 = block(async {
                entries = call(
                    world,
                    "builtins:list",
                    Args::new([call(
                        world,
                        "os:scandir",
                        Args::new([op(world, Op::Div, &wt, &rel).await?]),
                    )
                    .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        world
                            .set(&scan, "blind", {
                                let mut shown_3 = String::new();
                                shown_3.push_str("could not read ");
                                shown_3 += &shown(world, &rel, ' ', "").await?;
                                shown_3.push_str(": ");
                                shown_3 += &shown(
                                    world,
                                    &{
                                        let first_4 = world.get(&exc, "strerror").await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            exc.clone()
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_3)
                            })
                            .await?;
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut each_5 = Each::of(world, &entries).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                entry = thing_6;
                let own_7 = scan.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_7, "entries").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_7, "entries", new).await?;
                if ordered(
                    world,
                    &world.get(&scan, "entries").await?,
                    &world
                        .look_up("hermes_cli.worktree_retention:_MAX_ENTRIES")
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .set(&scan, "blind", {
                            let mut shown_8 = String::new();
                            shown_8.push_str("over ");
                            shown_8 += &shown(
                                world,
                                &world
                                    .look_up("hermes_cli.worktree_retention:_MAX_ENTRIES")
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(" entries; cannot rule out an embedded repository");
                            Val::from(shown_8)
                        })
                        .await?;
                    return Ok(Val::None);
                }
                if equal(world, &world.get(&entry, "name").await?, &text(".git")).await? {
                    world
                        .call(
                            &world.get(&scan, "embedded").await?,
                            "append",
                            Args::new([rel.clone()]),
                        )
                        .await?;
                    continue;
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &entry,
                                "is_dir",
                                Args::default().with("follow_symlinks", Val::Bool(false)),
                            )
                            .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &is_junction,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "hermes_cli.worktree_retention:Path",
                                        Args::new([world.get(&entry, "path").await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    world
                        .call(
                            &stack,
                            "append",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9 += &shown(world, &rel, ' ', "").await?;
                                shown_9.push_str("/");
                                shown_9 +=
                                    &shown(world, &world.get(&entry, "name").await?, ' ', "")
                                        .await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.worktree_retention:_ignored_entries`
fn ignored_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt = locals.take("wt");
        let env = locals.take("env");
        let archiveerror = world
            .look_up("hermes_cli.worktree_archive:ArchiveError")
            .await?;
        let mut out = Val::None;
        let mut done_1 = block(async {
            out = call(
                world,
                "hermes_cli.worktree_retention:_git",
                Args::new([
                    list(vec![
                        text("ls-files"),
                        text("--others"),
                        text("--ignored"),
                        text("--exclude-standard"),
                        text("--directory"),
                        text("--no-empty-directory"),
                        text("-z"),
                    ]),
                    wt.clone(),
                    env.clone(),
                ]),
            )
            .await?;
            return Ok(Flow::Return(list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&out, "split", Args::new([text("\u{0}")]))
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !world.is_true(&p).await? {
                        continue;
                    }
                    all_2.push(p.clone());
                }
                all_2
            })));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &archiveerror).await? {
                done_1 = block(async {
                    out = call(
                        world,
                        "hermes_cli.worktree_retention:_git",
                        Args::new([
                            list(vec![
                                text("status"),
                                text("--porcelain"),
                                text("-z"),
                                text("--ignored=traditional"),
                                text("--untracked-files=normal"),
                                text("--no-renames"),
                            ]),
                            wt.clone(),
                            env.clone(),
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .call(&out, "split", Args::new([text("\u{0}")]))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let e = thing_8;
                            if !(world
                                .is_true(
                                    &world
                                        .call(&e, "startswith", Args::new([text("!! ")]))
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_6.push(
                                item(
                                    world,
                                    &e,
                                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                                )
                                .await?,
                            );
                        }
                        all_6
                    })));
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

/// `hermes_cli.worktree_retention:scan_tree`
fn scan_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt_path = locals.take("wt_path");
        let wt = call(
            world,
            "hermes_cli.worktree_retention:Path",
            Args::new([wt_path.clone()]),
        )
        .await?;
        let env = call(
            world,
            "hermes_cli.worktree_retention:_env",
            Args::new([wt.clone()]),
        )
        .await?;
        let scan = call(
            world,
            "hermes_cli.worktree_retention:_Scan",
            Args::default(),
        )
        .await?;
        let untracked = call(
            world,
            "hermes_cli.worktree_retention:_git",
            Args::new([
                list(vec![
                    text("ls-files"),
                    text("--others"),
                    text("--exclude-standard"),
                    text("-z"),
                ]),
                wt.clone(),
                env.clone(),
            ]),
        )
        .await?;
        let own_1 = scan.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "embedded").await?,
            &list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&untracked, "split", Args::new([text("\u{0}")]))
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !(world
                        .is_true(&world.call(&p, "endswith", Args::new([text("/")])).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(world.call(&p, "rstrip", Args::new([text("/")])).await?);
                }
                all_2
            }),
        )
        .await?;
        world.set(&own_1, "embedded", new).await?;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.worktree_retention:_ignored_entries",
                Args::new([wt.clone(), env.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let rel = thing_6;
            let rel_clean = world.call(&rel, "rstrip", Args::new([text("/")])).await?;
            let path = op(world, Op::Div, &wt, &rel_clean).await?;
            if !(world
                .is_true(&world.call(&rel, "endswith", Args::new([text("/")])).await?)
                .await?)
                || world
                    .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                    .await?
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &path, &text(".git")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.get(&scan, "embedded").await?,
                        "append",
                        Args::new([rel_clean.clone()]),
                    )
                    .await?;
                continue;
            }
            let sub = call(
                world,
                "hermes_cli.worktree_retention:_Scan",
                Args::default(),
            )
            .await?;
            call(
                world,
                "hermes_cli.worktree_retention:_walk",
                Args::new([sub.clone(), wt.clone(), rel_clean.clone()]),
            )
            .await?;
            let own_7 = scan.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_7, "embedded").await?,
                &world.get(&sub, "embedded").await?,
            )
            .await?;
            world.set(&own_7, "embedded", new).await?;
            let own_8 = scan.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_8, "entries").await?,
                &world.get(&sub, "entries").await?,
            )
            .await?;
            world.set(&own_8, "entries", new).await?;
            if world.is_true(&world.get(&sub, "blind").await?).await? {
                world
                    .set(&scan, "blind", world.get(&sub, "blind").await?)
                    .await?;
                break;
            }
        }
        Ok(scan.clone())
    })
}

/// `hermes_cli.worktree_retention:hidden_index_edits`
fn hidden_index_edits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt_path = locals.take("wt_path");
        let mut env = locals.take("env");
        let wt = call(
            world,
            "hermes_cli.worktree_retention:Path",
            Args::new([wt_path.clone()]),
        )
        .await?;
        env = {
            let first_1 = env.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.worktree_retention:_env",
                    Args::new([wt.clone()]),
                )
                .await?
            }
        };
        let flagged = list(vec![]);
        let mut rel = Val::None;
        let mut path = Val::None;
        let mut each_2 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.worktree_retention:_git",
                        Args::new([
                            list(vec![text("ls-files"), text("-v"), text("-s"), text("-z")]),
                            wt.clone(),
                            env.clone(),
                        ]),
                    )
                    .await?,
                    "split",
                    Args::new([text("\u{0}")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let record = thing_3;
            let [part_4, part_5, part_6] = unpack(
                world,
                &world
                    .call(&record, "partition", Args::new([text("\t")]))
                    .await?,
            )
            .await?;
            let meta = part_4;
            let _unused = part_5;
            rel = part_6;
            let parts = world.call(&meta, "split", Args::default()).await?;
            if !world.is_true(&rel).await?
                || (!equal(
                    world,
                    &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    &Val::Int(4),
                )
                .await?)
                || !((equal(world, &item(world, &parts, &Val::Int(0)).await?, &text("S")).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &parts, &Val::Int(0)).await?,
                                    "islower",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
            {
                continue;
            }
            path = op(world, Op::Div, &wt, &rel).await?;
            if !(world
                .is_true(&call(world, "posixpath:lexists", Args::new([path.clone()])).await?)
                .await?)
            {
                if !equal(world, &item(world, &parts, &Val::Int(0)).await?, &text("S")).await? {
                    world
                        .call(&flagged, "append", Args::new([rel.clone()]))
                        .await?;
                }
                continue;
            }
            world
                .call(
                    &flagged,
                    "append",
                    Args::new([Val::tuple([
                        rel.clone(),
                        item(world, &parts, &Val::Int(1)).await?,
                        item(world, &parts, &Val::Int(2)).await?,
                    ])]),
                )
                .await?;
        }
        let edits = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &flagged).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let f = thing_9;
                if !(world.is_instance(&f, &world.name("builtins:str")?).await?) {
                    continue;
                }
                all_7.push(f.clone());
            }
            all_7
        });
        let mut data = Val::None;
        let mut each_10 = Each::of(
            world,
            &world
                .iterator(&list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(world, &flagged).await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let f = thing_17;
                        if !(!(world.is_instance(&f, &world.name("builtins:str")?).await?)) {
                            continue;
                        }
                        all_15.push(f.clone());
                    }
                    all_15
                }))
                .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13, part_14] = unpack(world, &thing_11).await?;
            rel = part_12;
            let mode = part_13;
            let sha = part_14;
            path = op(world, Op::Div, &wt, &rel).await?;
            if equal(world, &mode, &text("120000")).await? {
                data = if world
                    .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &call(world, "os:readlink", Args::new([path.clone()])).await?,
                            "encode",
                            Args::new([text("utf-8"), text("surrogateescape")]),
                        )
                        .await?
                } else {
                    Val::None
                };
            } else {
                data = if world
                    .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                    .await?
                    || !(world
                        .is_true(&world.call(&path, "is_file", Args::default()).await?)
                        .await?)
                {
                    Val::None
                } else {
                    world.call(&path, "read_bytes", Args::default()).await?
                };
            }
            if data.is_none() {
                world
                    .call(&edits, "append", Args::new([rel.clone()]))
                    .await?;
                continue;
            }
            if (!equal(
                world,
                &call(
                    world,
                    "hermes_cli.worktree_retention:_hash",
                    Args::new([wt.clone(), env.clone(), data.clone(), rel.clone()])
                        .with("raw", Val::Bool(true)),
                )
                .await?,
                &sha,
            )
            .await?)
                && (!equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.worktree_retention:_hash",
                        Args::new([wt.clone(), env.clone(), data.clone(), rel.clone()])
                            .with("raw", Val::Bool(false)),
                    )
                    .await?,
                    &sha,
                )
                .await?)
            {
                world
                    .call(&edits, "append", Args::new([rel.clone()]))
                    .await?;
            }
        }
        Ok(edits.clone())
    })
}

/// `hermes_cli.worktree_retention:_hash`
fn hash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt = locals.take("wt");
        let env = locals.take("env");
        let data = locals.take("data");
        let rel = locals.take("rel");
        let raw = locals.take("raw");
        let args_ = op(
            world,
            Op::Add,
            &list(vec![text("hash-object"), text("--stdin")]),
            &if world.is_true(&raw).await? {
                list(vec![text("--no-filters")])
            } else {
                list(vec![{
                    let mut shown_1 = String::new();
                    shown_1.push_str("--path=");
                    shown_1 += &shown(world, &rel, ' ', "").await?;
                    Val::from(shown_1)
                }])
            },
        )
        .await?;
        let result = call(
            world,
            "subprocess:run",
            Args::new([list({
                let mut all_2 = Vec::new();
                all_2.push(world.get(&env, "git").await?);
                all_2.extend(world.items(&args_).await?);
                all_2
            })])
            .with(
                "cwd",
                call(world, "builtins:str", Args::new([wt.clone()])).await?,
            )
            .with("env", world.get(&env, "env").await?)
            .with("input", data.clone())
            .with("capture_output", Val::Bool(true))
            .with("timeout", Val::Int(60))
            .with("check", Val::Bool(false)),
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
                        &world
                            .call(
                                &world.get(&result, "stdout").await?,
                                "decode",
                                Args::new([text("ascii"), text("replace")]),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.worktree_retention:private_worktree_refs`
fn private_worktree_refs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt_path = locals.take("wt_path");
        let mut env = locals.take("env");
        let wt = call(
            world,
            "hermes_cli.worktree_retention:Path",
            Args::new([wt_path.clone()]),
        )
        .await?;
        env = {
            let first_1 = env.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.worktree_retention:_env",
                    Args::new([wt.clone()]),
                )
                .await?
            }
        };
        let out = call(
            world,
            "hermes_cli.worktree_retention:_git",
            Args::new([
                list({
                    let mut all_2 = Vec::new();
                    all_2.push(text("for-each-ref"));
                    all_2.push(text("--format=%(refname)%00%(objectname)"));
                    all_2.extend(
                        world
                            .items(
                                &world
                                    .look_up("hermes_cli.worktree_retention:_PER_WORKTREE_REFS")
                                    .await?,
                            )
                            .await?,
                    );
                    all_2
                }),
                wt.clone(),
                env.clone(),
            ]),
        )
        .await?;
        let private = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &world.call(&out, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(&line, "partition", Args::new([text("\u{0}")]))
                    .await?,
            )
            .await?;
            let name = part_5;
            let _unused = part_6;
            let sha = part_7;
            if world.is_true(&sha).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.worktree_retention:_git",
                                    Args::new([
                                        list(vec![
                                            text("rev-list"),
                                            text("--max-count=1"),
                                            sha.clone(),
                                            text("--not"),
                                            text("--branches"),
                                            text("--tags"),
                                            text("--remotes"),
                                            text("--glob=refs/hermes/archive/*"),
                                        ]),
                                        wt.clone(),
                                        env.clone(),
                                    ]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(&private, "append", Args::new([name.clone()]))
                    .await?;
            }
        }
        Ok(private.clone())
    })
}

/// `hermes_cli.worktree_retention:_named`
fn named(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paths = locals.take("paths");
        let more = locals.take("more");
        let extra = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([paths.clone()])).await?,
            &world
                .look_up("hermes_cli.worktree_retention:_NAMED")
                .await?,
        )
        .await?;
        let tail = if ordered(world, &extra, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" (+");
                shown_1 += &shown(world, &extra, ' ', "").await?;
                shown_1.push_str(" more)");
                Val::from(shown_1)
            }
        } else {
            if world.is_true(&more).await? {
                text(" (+more)")
            } else {
                text("")
            }
        };
        op(
            world,
            Op::Add,
            &world
                .call(
                    &text(", "),
                    "join",
                    Args::new([item(
                        world,
                        &paths,
                        &slice(
                            world,
                            Val::None,
                            world
                                .look_up("hermes_cli.worktree_retention:_NAMED")
                                .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
            &tail,
        )
        .await
    })
}

/// `hermes_cli.worktree_retention:removal_blocker`
fn removal_blocker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wt_path = locals.take("wt_path");
        let skipped = locals.take("skipped");
        let gitlinks = locals.take("gitlinks");
        let archiveerror = world
            .look_up("hermes_cli.worktree_archive:ArchiveError")
            .await?;
        let submodule_work = world
            .look_up("hermes_cli.worktree_archive:submodule_work")
            .await?;
        let mut done_1 = block(async {
            let why = world
                .call(
                    &submodule_work,
                    "__call__",
                    Args::new([wt_path.clone()]).with("gitlinks", gitlinks.clone()),
                )
                .await?;
            if world.is_true(&why).await? {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .look_up("hermes_cli.worktree_retention:KEEP_SUBMODULE_WORK")
                        .await?,
                    why.clone(),
                ])));
            }
            let scan = call(
                world,
                "hermes_cli.worktree_retention:scan_tree",
                Args::new([wt_path.clone()]),
            )
            .await?;
            if world.is_true(&world.get(&scan, "embedded").await?).await? {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .look_up("hermes_cli.worktree_retention:KEEP_UNARCHIVABLE")
                        .await?,
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("embedded repository ");
                        shown_2 += &shown(
                            world,
                            &item(world, &world.get(&scan, "embedded").await?, &Val::Int(0))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(" cannot be archived");
                        Val::from(shown_2)
                    },
                ])));
            }
            if world.is_true(&world.get(&scan, "blind").await?).await? {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .look_up("hermes_cli.worktree_retention:KEEP_UNARCHIVABLE")
                        .await?,
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("ignored files: ");
                        shown_3 +=
                            &shown(world, &world.get(&scan, "blind").await?, ' ', "").await?;
                        Val::from(shown_3)
                    },
                ])));
            }
            let refs = call(
                world,
                "hermes_cli.worktree_retention:private_worktree_refs",
                Args::new([wt_path.clone()]),
            )
            .await?;
            if world.is_true(&refs).await? {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .look_up("hermes_cli.worktree_retention:KEEP_WORKTREE_REFS")
                        .await?,
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("per-worktree ref ");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.worktree_retention:_named",
                                Args::new([refs.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(" holds commits no branch has");
                        Val::from(shown_4)
                    },
                ])));
            }
            if world.is_true(&skipped).await? {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .look_up("hermes_cli.worktree_retention:KEEP_LARGE_UNTRACKED")
                        .await?,
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("untracked file(s) over the archive size cap: ");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.worktree_retention:_named",
                                Args::new([list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 = Each::of(world, &skipped).await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let s = thing_8;
                                        all_6.push(item(world, &s, &text("path")).await?);
                                    }
                                    all_6
                                })]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    },
                ])));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    archiveerror.clone(),
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_9.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        world
                            .look_up("hermes_cli.worktree_retention:KEEP_UNARCHIVABLE")
                            .await?,
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("could not verify the tree is safe to remove: ");
                            shown_10 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_10)
                        },
                    ])));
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.worktree_retention:_env", env),
    code!("hermes_cli.worktree_retention:_git", git),
    code!("hermes_cli.worktree_retention:_walk", walk),
    code!(
        "hermes_cli.worktree_retention:_ignored_entries",
        ignored_entries
    ),
    code!("hermes_cli.worktree_retention:scan_tree", scan_tree),
    code!(
        "hermes_cli.worktree_retention:hidden_index_edits",
        hidden_index_edits
    ),
    code!("hermes_cli.worktree_retention:_hash", hash),
    code!(
        "hermes_cli.worktree_retention:private_worktree_refs",
        private_worktree_refs
    ),
    code!("hermes_cli.worktree_retention:_named", named),
    code!(
        "hermes_cli.worktree_retention:removal_blocker",
        removal_blocker
    ),
];
