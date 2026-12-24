//! `hermes_cli.gitlock` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gitlock:_git_proc_running`
fn git_proc_running(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let mut psutil = Val::None;
            let mut done_1 = block(async {
                psutil = world.look_up("psutil").await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            } else if matches!(done_1, Ok(Flow::Next)) {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.gitlock:_psutil_git_running",
                            Args::new([psutil.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let git_program = world
            .look_up("hermes_cli._early_recovery:_git_program")
            .await?;
        let mut proc = Val::None;
        let mut done_3 = block(async {
            let argv = if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                list(vec![
                    text("tasklist"),
                    text("/FO"),
                    text("CSV"),
                    text("/NH"),
                ])
            } else {
                list(vec![
                    text("pgrep"),
                    world.look_up("hermes_cli.gitlock:_PGREP_GIT").await?,
                ])
            };
            proc = call(
                world,
                "subprocess:run",
                Args::new([argv.clone()])
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(10))
                    .with(
                        "creationflags",
                        call(
                            world,
                            "hermes_cli.gitlock:windows_hide_flags",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("check", Val::Bool(false)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gitlock:logger").await?,
                            "debug",
                            Args::new([text(
                                "git process probe failed; assuming git may be running",
                            )])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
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
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok({
                let first_9 = Val::Bool(
                    !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?,
                );
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    Val::Bool({
                        let mut found_5 = false;
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&proc, "stdout").await?,
                                    "splitlines",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let line = thing_8;
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &git_program,
                                            "__call__",
                                            Args::new([world
                                                .call(
                                                    &item(
                                                        world,
                                                        &world
                                                            .call(
                                                                &line,
                                                                "split",
                                                                Args::new([text(","), Val::Int(1)]),
                                                            )
                                                            .await?,
                                                        &Val::Int(0),
                                                    )
                                                    .await?,
                                                    "strip",
                                                    Args::new([text("\"")]),
                                                )
                                                .await?]),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                found_5 = true;
                                break 'search_6;
                            }
                        }
                        found_5
                    })
                }
            });
        }
        Ok(Val::Bool(
            !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `hermes_cli.gitlock:_psutil_git_running`
fn psutil_git_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let psutil = locals.take("psutil");
        let git_program = world
            .look_up("hermes_cli._early_recovery:_git_program")
            .await?;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &world.call(&psutil, "process_iter", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let proc = thing_3;
                let mut done_4 = block(async {
                    if !world
                        .call(
                            &git_program,
                            "__call__",
                            Args::new([world.call(&proc, "name", Args::default()).await?]),
                        )
                        .await?
                        .is_none()
                    {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.get(&psutil, "NoSuchProcess").await?).await? {
                        done_4 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.gitlock:logger").await?,
                            "debug",
                            Args::new([text(
                                "git process scan failed; assuming git may be running",
                            )])
                            .with("exc_info", error_6.clone()),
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
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.gitlock:_sweep_stale`
fn sweep_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let candidates = locals.take("candidates");
        let min_age_seconds = locals.take("min_age_seconds");
        let default_age = locals.take("default_age");
        let skip_msg = locals.take("skip_msg");
        let log_removed = locals.take("log_removed");
        if !(world
            .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gitlock:_git_proc_running",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.gitlock:logger").await?,
                    "debug",
                    Args::new([skip_msg.clone()]),
                )
                .await?;
            return Ok(list(vec![]));
        }
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &if !min_age_seconds.is_none() {
                min_age_seconds.clone()
            } else {
                default_age.clone()
            },
        )
        .await?;
        let removed = list(vec![]);
        let mut st = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&candidates, "__call__", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let mut done_3 = block(async {
                if world
                    .is_true(&world.call(&entry, "is_file", Args::default()).await?)
                    .await?
                    && (ordered(
                        world,
                        &world
                            .get(
                                &{
                                    st = world.call(&entry, "stat", Args::default()).await?;
                                    st.clone()
                                },
                                "st_mtime",
                            )
                            .await?,
                        &cutoff,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                        let mut done_4 = block(async {
                            call(world, "os:chmod", Args::new([entry.clone(), Val::Int(438)]))
                                .await?;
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
                    }
                    world.call(&entry, "unlink", Args::default()).await?;
                    world
                        .call(
                            &removed,
                            "append",
                            Args::new([
                                call(world, "builtins:str", Args::new([entry.clone()])).await?
                            ]),
                        )
                        .await?;
                    world
                        .call(
                            &log_removed,
                            "__call__",
                            Args::new([entry.clone(), world.get(&st, "st_size").await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.gitlock:logger").await?,
                                "warning",
                                Args::new([
                                    text("Could not clear %s (skipping): %s"),
                                    entry.clone(),
                                    exc.clone(),
                                ]),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(removed.clone())
    })
}

/// `hermes_cli.gitlock:_pack_dir`
fn pack_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let git_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.gitlock:Path",
                Args::new([repo_root.clone()]),
            )
            .await?,
            &text(".git"),
        )
        .await?;
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &if world
                    .is_true(&world.call(&git_dir, "is_dir", Args::default()).await?)
                    .await?
                {
                    git_dir.clone()
                } else {
                    call(
                        world,
                        "hermes_cli.gitlock:Path",
                        Args::new([repo_root.clone()]),
                    )
                    .await?
                },
                &text("objects"),
            )
            .await?,
            &text("pack"),
        )
        .await
    })
}

/// `hermes_cli.gitlock:mark_unmarked_packs_promisor`
fn mark_unmarked_packs_promisor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let mut marked = Val::Int(0);
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.gitlock:_pack_dir",
                        Args::new([repo_root.clone()]),
                    )
                    .await?,
                    "glob",
                    Args::new([text("pack-*.pack")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pack = thing_2;
            let marker = world
                .call(&pack, "with_suffix", Args::new([text(".promisor")]))
                .await?;
            let mut done_3 = block(async {
                let scope_4 = call(
                    world,
                    "builtins:open",
                    Args::new([marker.clone(), text("xb")]),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    marked = change(world, Op::Add, &marked, &Val::Int(1)).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:FileExistsError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.gitlock:logger").await?,
                                "warning",
                                Args::new([
                                    text("Could not mark %s as a partial-clone pack: %s"),
                                    pack.clone(),
                                    exc.clone(),
                                ]),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if world.is_true(&marked).await? {
            world
                .call(
                    &world.look_up("hermes_cli.gitlock:logger").await?,
                    "info",
                    Args::new([
                        text("Marked %d pack(s) in %s as partial-clone packs"),
                        marked.clone(),
                        repo_root.clone(),
                    ]),
                )
                .await?;
        }
        Ok(marked.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.gitlock:_git_proc_running", git_proc_running),
    code!("hermes_cli.gitlock:_psutil_git_running", psutil_git_running),
    code!("hermes_cli.gitlock:_sweep_stale", sweep_stale),
    code!("hermes_cli.gitlock:_pack_dir", pack_dir),
    code!(
        "hermes_cli.gitlock:mark_unmarked_packs_promisor",
        mark_unmarked_packs_promisor
    ),
];
