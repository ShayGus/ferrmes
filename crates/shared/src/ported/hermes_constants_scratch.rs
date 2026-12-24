//! `hermes_constants_scratch` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_constants_scratch:_PruneLogHandler.doRollover`
fn prune_log_handler_do_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:FileNotFoundError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &call(
                        world,
                        "builtins:super",
                        Args::new([
                            world.class_value("hermes_constants_scratch:_PruneLogHandler"),
                            this.clone(),
                        ]),
                    )
                    .await?,
                    "doRollover",
                    Args::default(),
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
        Ok(Val::None)
    })
}

/// `hermes_constants_scratch:_open_prune_log`
fn open_prune_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_file = locals.take("log_file");
        if log_file.is_none() {
            return world.look_up("hermes_constants_scratch:logger").await;
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&log_file, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_constants_scratch:logger").await?,
                            "warning",
                            Args::new([
                                text("scratch prune: cannot create %s: %s"),
                                world.get(&log_file, "parent").await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        world.look_up("hermes_constants_scratch:logger").await?,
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
        let audit = call(
            world,
            "logging:Logger",
            Args::new([
                world
                    .get(
                        &world.look_up("hermes_constants_scratch:logger").await?,
                        "name",
                    )
                    .await?,
                world.look_up("logging:INFO").await?,
            ]),
        )
        .await?;
        world
            .set(
                &audit,
                "parent",
                world.look_up("hermes_constants_scratch:logger").await?,
            )
            .await?;
        let handler = call(
            world,
            "hermes_constants_scratch:_PruneLogHandler",
            Args::new([log_file.clone()])
                .with(
                    "maxBytes",
                    world
                        .look_up("hermes_constants_scratch:_PRUNE_LOG_MAX_BYTES")
                        .await?,
                )
                .with(
                    "backupCount",
                    world
                        .look_up("hermes_constants_scratch:_PRUNE_LOG_BACKUPS")
                        .await?,
                )
                .with("encoding", text("utf-8"))
                .with("errors", text("backslashreplace"))
                .with("delay", Val::Bool(true)),
        )
        .await?;
        world
            .call(
                &handler,
                "setFormatter",
                Args::new([call(
                    world,
                    "logging:Formatter",
                    Args::new([text("%(asctime)s %(message)s")]),
                )
                .await?]),
            )
            .await?;
        world
            .call(&audit, "addHandler", Args::new([handler.clone()]))
            .await?;
        Ok(audit.clone())
    })
}

/// `hermes_constants_scratch:_tree_bytes`
fn tree_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut total = Val::None;
        let mut done_1 = block(async {
            total = world
                .get(
                    &call(world, "os:lstat", Args::new([path.clone()])).await?,
                    "st_size",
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
        let stack = if world
            .is_true(&world.call(&path, "is_dir", Args::default()).await?)
            .await?
            && !(world
                .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                .await?)
        {
            list(vec![
                call(world, "builtins:str", Args::new([path.clone()])).await?,
            ])
        } else {
            list(vec![])
        };
        let mut it = Val::None;
        let mut child = Val::None;
        while world.is_true(&stack).await? {
            let mut done_3 = block(async {
                let scope_4 = call(
                    world,
                    "os:scandir",
                    Args::new([world.call(&stack, "pop", Args::default()).await?]),
                )
                .await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    it = entered_6;
                    let mut each_7 = Each::of(world, &it).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        child = thing_8;
                        let mut done_9 = block(async {
                            total = change(
                                world,
                                Op::Add,
                                &total,
                                &world
                                    .get(
                                        &world
                                            .call(
                                                &child,
                                                "stat",
                                                Args::default()
                                                    .with("follow_symlinks", Val::Bool(false)),
                                            )
                                            .await?,
                                        "st_size",
                                    )
                                    .await?,
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_10) = &done_9 {
                            let error_10 = error_10.clone();
                            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                                done_9 = block(async {
                                    return Ok(Flow::Continue);
                                })
                                .await;
                            }
                        }
                        match done_9? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Break => break,
                            Flow::Continue => continue,
                        }
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &child,
                                        "is_dir",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &stack,
                                    "append",
                                    Args::new([world.get(&child, "path").await?]),
                                )
                                .await?;
                        }
                    }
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
            if let Err(error_11) = &done_3 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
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
        Ok(total.clone())
    })
}

/// `hermes_constants_scratch:written_since`
fn written_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mtime = locals.take("mtime");
        let cutoff = locals.take("cutoff");
        let now = locals.take("now");
        Ok(Val::Bool('compare: {
            let side_3 = cutoff.clone();
            let side_1 = mtime.clone();
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = op(
                world,
                Op::Add,
                &now,
                &world
                    .look_up("hermes_constants_scratch:_CLOCK_SKEW_ALLOWANCE_SECONDS")
                    .await?,
            )
            .await?;
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }))
    })
}

/// `hermes_constants_scratch:subtree_touch_state`
fn subtree_touch_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let cutoff = locals.take("cutoff");
        item(
            world,
            &call(
                world,
                "hermes_constants_scratch:_scan_subtree",
                Args::new([path.clone(), cutoff.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `hermes_constants_scratch:_scan_subtree`
fn scan_subtree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let cutoff = locals.take("cutoff");
        let now = call(world, "time:time", Args::default()).await?;
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_constants_scratch:written_since",
                        Args::new([
                            world
                                .get(
                                    &call(world, "os:lstat", Args::new([path.clone()])).await?,
                                    "st_mtime",
                                )
                                .await?,
                            cutoff.clone(),
                            now.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    world.look_up("hermes_constants_scratch:_TOUCHED").await?,
                    Val::None,
                ])));
            }
            if !(world
                .is_true(&world.call(&path, "is_dir", Args::default()).await?)
                .await?)
                || world
                    .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                    .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    world.look_up("hermes_constants_scratch:_IDLE").await?,
                    Val::None,
                ])));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        world
                            .look_up("hermes_constants_scratch:_SCAN_FAILED")
                            .await?,
                        Val::None,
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
        let stack = list(vec![
            call(world, "builtins:str", Args::new([path.clone()])).await?,
        ]);
        let mut it = Val::None;
        let mut child = Val::None;
        let mut st = Val::None;
        let mut exc = Val::None;
        while world.is_true(&stack).await? {
            let current = world.call(&stack, "pop", Args::default()).await?;
            let mut done_3 = block(async {
                let scope_4 = call(world, "os:scandir", Args::new([current.clone()])).await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    it = entered_6;
                    let mut each_7 = Each::of(world, &it).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        child = thing_8;
                        let mut done_9 = block(async {
                            st = world
                                .call(
                                    &child,
                                    "stat",
                                    Args::default().with("follow_symlinks", Val::Bool(false)),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_10) = &done_9 {
                            let error_10 = error_10.clone();
                            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                                exc = Val::from(error_10.clone());
                                done_9 = block(async {
                                    return Ok(Flow::Return(Val::tuple([
                                        world
                                            .look_up("hermes_constants_scratch:_SCAN_FAILED")
                                            .await?,
                                        if world
                                            .is_true(
                                                &world
                                                    .call(
                                                        &world
                                                            .look_up(
                                                                "hermes_constants_scratch:stuck",
                                                            )
                                                            .await?,
                                                        "is_permission_error",
                                                        Args::new([exc.clone()]),
                                                    )
                                                    .await?,
                                            )
                                            .await?
                                        {
                                            current.clone()
                                        } else {
                                            Val::None
                                        },
                                    ])));
                                })
                                .await;
                            }
                        }
                        match done_9? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Break => break,
                            Flow::Continue => continue,
                        }
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_constants_scratch:written_since",
                                    Args::new([
                                        world.get(&st, "st_mtime").await?,
                                        cutoff.clone(),
                                        now.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                            && !((ordered(
                                world,
                                &world.get(&st, "st_nlink").await?,
                                &Val::Int(1),
                                std::cmp::Ordering::is_gt,
                            )
                            .await?)
                                && world
                                    .is_true(
                                        &world
                                            .call(
                                                &child,
                                                "is_file",
                                                Args::default()
                                                    .with("follow_symlinks", Val::Bool(false)),
                                            )
                                            .await?,
                                    )
                                    .await?)
                        {
                            return Ok(Flow::Return(Val::tuple([
                                world.look_up("hermes_constants_scratch:_TOUCHED").await?,
                                Val::None,
                            ])));
                        }
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &child,
                                        "is_dir",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &stack,
                                    "append",
                                    Args::new([world.get(&child, "path").await?]),
                                )
                                .await?;
                        }
                    }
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
            if let Err(error_11) = &done_3 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_11.clone());
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            world
                                .look_up("hermes_constants_scratch:_SCAN_FAILED")
                                .await?,
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &world
                                                .look_up("hermes_constants_scratch:stuck")
                                                .await?,
                                            "is_permission_error",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                current.clone()
                            } else {
                                Val::None
                            },
                        ])));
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
        Ok(Val::tuple([
            world.look_up("hermes_constants_scratch:_IDLE").await?,
            Val::None,
        ]))
    })
}

/// `hermes_constants_scratch:subtree_touched_since`
fn subtree_touched_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let cutoff = locals.take("cutoff");
        Ok(Val::Bool(
            !equal(
                world,
                &call(
                    world,
                    "hermes_constants_scratch:subtree_touch_state",
                    Args::new([path.clone(), cutoff.clone()]),
                )
                .await?,
                &world.look_up("hermes_constants_scratch:_IDLE").await?,
            )
            .await?,
        ))
    })
}

/// `hermes_constants_scratch:_under`
fn under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        Ok({
            let first_1 = Val::Bool(equal(world, &path, &root).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &path,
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

/// `hermes_constants_scratch:_entry_gone`
fn entry_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let top = item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "posixpath:relpath",
                        Args::new([path.clone(), root.clone()]),
                    )
                    .await?,
                    "split",
                    Args::new([world.look_up("os:sep").await?, Val::Int(1)]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok(Val::Bool(
            (!equal(world, &top, &world.look_up("os:curdir").await?).await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "posixpath:lexists",
                            Args::new([call(
                                world,
                                "posixpath:join",
                                Args::new([root.clone(), top.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?),
        ))
    })
}

/// `hermes_constants_scratch:_birth_stamp`
fn birth_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        if world
            .is_true(&world.look_up("hermes_constants_scratch:_HAS_PROC").await?)
            .await?
        {
            let stat = world
                .call(
                    &call(
                        world,
                        "hermes_constants_scratch:Path",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("/proc/");
                            shown_1 +=
                                &shown(world, &world.get(&proc, "pid").await?, ' ', "").await?;
                            shown_1.push_str("/stat");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                    "read_bytes",
                    Args::default(),
                )
                .await?;
            return call(
                world,
                "builtins:float",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &stat,
                                            "rsplit",
                                            Args::new([Val::from(vec![41]), Val::Int(1)]),
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(19),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await;
        }
        let process_birth = world
            .look_up("hermes_cli.process_identity:process_birth")
            .await?;
        world
            .call(&process_birth, "__call__", Args::new([proc.clone()]))
            .await
    })
}

/// `hermes_constants_scratch:_same_birth`
fn same_birth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let started = locals.take("started");
        let now = call(
            world,
            "hermes_constants_scratch:_birth_stamp",
            Args::new([proc.clone()]),
        )
        .await?;
        Ok(
            if world
                .is_true(&world.look_up("hermes_constants_scratch:_HAS_PROC").await?)
                .await?
            {
                Val::Bool(equal(world, &now, &started).await?)
            } else {
                Val::Bool(
                    ordered(
                        world,
                        &call(
                            world,
                            "builtins:abs",
                            Args::new([op(world, Op::Sub, &now, &started).await?]),
                        )
                        .await?,
                        &Val::Float(2.0),
                        std::cmp::Ordering::is_lt,
                    )
                    .await?,
                )
            },
        )
    })
}

/// `hermes_constants_scratch:lineage_with_start_times`
fn lineage_with_start_times(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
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
        let chain = NewDict::default().done();
        let mut done_3 = block(async {
            let mut proc = world.call(&psutil, "Process", Args::default()).await?;
            while !proc.is_none()
                && (!contains(world, &chain, &world.get(&proc, "pid").await?).await?)
            {
                let new_4 = call(
                    world,
                    "hermes_constants_scratch:_birth_stamp",
                    Args::new([proc.clone()]),
                )
                .await?;
                put_item(world, &chain, &world.get(&proc, "pid").await?, new_4).await?;
                proc = world.call(&proc, "parent", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.get(&psutil, "Error").await?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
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
            "builtins:list",
            Args::new([world.call(&chain, "items", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_constants_scratch:_own_lineage`
fn own_lineage(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let psutil = world.look_up("psutil").await?;
        if world
            .look_up("hermes_constants_scratch:_launcher_lineage")
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let pids = call(world, "builtins:set", Args::default()).await?;
        let mut done_1 = block(async {
            let mut proc = world.call(&psutil, "Process", Args::default()).await?;
            while !proc.is_none()
                && (!contains(world, &pids, &world.get(&proc, "pid").await?).await?)
            {
                world
                    .call(&pids, "add", Args::new([world.get(&proc, "pid").await?]))
                    .await?;
                proc = world.call(&proc, "parent", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.get(&psutil, "Error").await?,
                    world.name("builtins:OSError")?,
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
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_constants_scratch:_launcher_lineage")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let pid = part_5;
            let started = part_6;
            let mut done_7 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_constants_scratch:_same_birth",
                            Args::new([
                                world
                                    .call(&psutil, "Process", Args::new([pid.clone()]))
                                    .await?,
                                started.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&pids, "add", Args::new([pid.clone()])).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.get(&psutil, "NoSuchProcess").await?).await? {
                    done_7 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.get(&psutil, "Error").await?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:IndexError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_7 = block(async {
                        world.call(&pids, "add", Args::new([pid.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(pids.clone())
    })
}

/// `hermes_constants_scratch:_registered_live_pids`
fn registered_live_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let psutil = world.look_up("psutil").await?;
        let entry_still_running = world
            .look_up("hermes_cli.process_identity:entry_still_running")
            .await?;
        let spawner_is_dead = world
            .look_up("hermes_cli.process_identity:spawner_is_dead")
            .await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let root = world
            .call(
                &get_default_hermes_root,
                "__call__",
                Args::default().with("home", home.clone()),
            )
            .await?;
        let mut sources = list(vec![Val::tuple([
            op(world, Op::Div, &root, &text("spawn-ledger.json")).await?,
            text("create_time"),
        ])]);
        sources = change(
            world,
            Op::Add,
            &sources,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &set(world, vec![home.clone(), root.clone()]).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let base = thing_3;
                    all_1.push(Val::tuple([
                        op(world, Op::Div, &base, &text("processes.json")).await?,
                        text("host_start_time"),
                    ]));
                }
                all_1
            }),
        )
        .await?;
        let pids = call(world, "builtins:set", Args::default()).await?;
        let mut entries = Val::None;
        let mut entry = Val::None;
        let mut pid = Val::None;
        let mut stamp = Val::None;
        let mut alive = Val::None;
        let mut get_process_start_time = Val::None;
        let mut each_4 = Each::of(world, &sources).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let path = part_6;
            let stamp_key = part_7;
            let mut done_8 = block(async {
                entries = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_8 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut each_10 = Each::of(
                world,
                &if world
                    .is_instance(&entries, &world.name("builtins:list")?)
                    .await?
                {
                    entries.clone()
                } else {
                    list(vec![])
                },
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                entry = thing_11;
                let [part_12, part_13] = unpack(
                    world,
                    &if world
                        .is_instance(&entry, &world.name("builtins:dict")?)
                        .await?
                    {
                        Val::tuple([
                            world.call(&entry, "get", Args::new([text("pid")])).await?,
                            world
                                .call(&entry, "get", Args::new([stamp_key.clone()]))
                                .await?,
                        ])
                    } else {
                        Val::tuple([Val::None, Val::None])
                    },
                )
                .await?;
                pid = part_12;
                stamp = part_13;
                if !(world
                    .is_instance(&pid, &world.name("builtins:int")?)
                    .await?)
                    || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                    || (!equal(
                        world,
                        &world
                            .call(&entry, "get", Args::new([text("pid_scope"), text("host")]))
                            .await?,
                        &text("host"),
                    )
                    .await?)
                {
                    continue;
                }
                if (equal(
                    world,
                    &world
                        .call(&entry, "get", Args::new([text("purpose")]))
                        .await?,
                    &text("mcp-helper"),
                )
                .await?)
                    && matches!(
                        world
                            .call(&spawner_is_dead, "__call__", Args::new([entry.clone()]))
                            .await?,
                        Val::Bool(true)
                    )
                {
                    continue;
                }
                let mut done_14 = block(async {
                    if equal(world, &stamp_key, &text("create_time")).await? {
                        alive = world
                            .call(&entry_still_running, "__call__", Args::new([entry.clone()]))
                            .await?;
                    } else if stamp.is_none() {
                        alive = world
                            .call(&psutil, "pid_exists", Args::new([pid.clone()]))
                            .await?;
                    } else {
                        get_process_start_time = world
                            .look_up("gateway.status:get_process_start_time")
                            .await?;
                        alive = Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(
                                        &get_process_start_time,
                                        "__call__",
                                        Args::new([pid.clone()]),
                                    )
                                    .await?,
                                &stamp,
                            )
                            .await?,
                        );
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_15) = &done_14 {
                    let error_15 = error_15.clone();
                    if takes(
                        world,
                        &error_15,
                        &Val::tuple([
                            world.get(&psutil, "Error").await?,
                            world.name("builtins:OSError")?,
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_14 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_14? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world.is_true(&alive).await? {
                    world.call(&pids, "add", Args::new([pid.clone()])).await?;
                }
            }
        }
        Ok(pids.clone())
    })
}

/// `hermes_constants_scratch:_owned_by_hermes`
fn owned_by_hermes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let registered = locals.take("registered");
        let psutil = world.look_up("psutil").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_6 =
                    Val::Bool(contains(world, &registered, &world.get(&proc, "pid").await?).await?);
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::Bool({
                        let mut found_2 = false;
                        let mut each_4 =
                            Each::of(world, &world.call(&proc, "parents", Args::default()).await?)
                                .await?;
                        'search_3: while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            if ((contains(world, &registered, &world.get(&p, "pid").await?)
                                .await?)
                                && (!equal(world, &world.get(&p, "pid").await?, &Val::Int(1))
                                    .await?))
                            {
                                found_2 = true;
                                break 'search_3;
                            }
                        }
                        found_2
                    })
                }
            }));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.get(&psutil, "Error").await?,
                    world.name("builtins:OSError")?,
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

/// `hermes_constants_scratch:reap_processes_rooted_in`
fn reap_processes_rooted_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch_root = locals.take("scratch_root");
        let doomed = locals.take("doomed");
        let audit = locals.take("audit");
        let psutil = world.look_up("psutil").await?;
        let root = call(
            world,
            "posixpath:realpath",
            Args::new([call(world, "builtins:str", Args::new([scratch_root.clone()])).await?]),
        )
        .await?;
        let targets = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &doomed).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                all_1.push(
                    call(
                        world,
                        "posixpath:realpath",
                        Args::new([call(world, "builtins:str", Args::new([p.clone()])).await?]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let skip = call(
            world,
            "hermes_constants_scratch:_own_lineage",
            Args::default(),
        )
        .await?;
        let uid = if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("getuid")]),
                )
                .await?,
            )
            .await?
        {
            call(world, "os:getuid", Args::default()).await?
        } else {
            Val::None
        };
        let mut victims = list(vec![]);
        let lineage = list(vec![]);
        let mut proc = Val::None;
        let mut cwd = Val::None;
        let mut cwd_path = Val::None;
        let mut each_4 = Each::of(
            world,
            &world
                .call(
                    &psutil,
                    "process_iter",
                    Args::new([list(vec![text("pid")])]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            proc = thing_5;
            let mut done_6 = block(async {
                if !uid.is_none()
                    && (!equal(
                        world,
                        &world
                            .get(&world.call(&proc, "uids", Args::default()).await?, "real")
                            .await?,
                        &uid,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                cwd = world.call(&proc, "cwd", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.get(&psutil, "Error").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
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
            if !world.is_true(&cwd).await? {
                continue;
            }
            let deleted = world
                .call(&cwd, "endswith", Args::new([text(" (deleted)")]))
                .await?;
            cwd_path = if world.is_true(&deleted).await? {
                item(
                    world,
                    &cwd,
                    &slice(
                        world,
                        Val::None,
                        negative(
                            world,
                            &call(world, "builtins:len", Args::new([text(" (deleted)")])).await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                cwd.clone()
            };
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_constants_scratch:_under",
                        Args::new([cwd_path.clone(), root.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let gone = {
                let first_8 = {
                    let first_9 = deleted.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::Bool(
                            !(world
                                .is_true(
                                    &call(world, "posixpath:exists", Args::new([cwd_path.clone()]))
                                        .await?,
                                )
                                .await?),
                        )
                    }
                };
                if world.is_true(&first_8).await? {
                    call(
                        world,
                        "hermes_constants_scratch:_entry_gone",
                        Args::new([cwd_path.clone(), root.clone()]),
                    )
                    .await?
                } else {
                    first_8
                }
            };
            if world.is_true(&gone).await? || {
                let mut found_10 = false;
                let mut each_12 = Each::of(world, &targets).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let t = thing_13;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "hermes_constants_scratch:_under",
                                Args::new([cwd_path.clone(), t.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_10 = true;
                        break 'search_11;
                    }
                }
                found_10
            } {
                world
                    .call(
                        &if skip.is_none()
                            || (contains(world, &skip, &world.get(&proc, "pid").await?).await?)
                        {
                            lineage.clone()
                        } else {
                            victims.clone()
                        },
                        "append",
                        Args::new([Val::tuple([proc.clone(), cwd_path.clone()])]),
                    )
                    .await?;
            }
        }
        let registered = if world.is_true(&victims).await? {
            call(
                world,
                "hermes_constants_scratch:_registered_live_pids",
                Args::new([world
                    .get(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_constants_scratch:Path",
                                    Args::new([scratch_root.clone()]),
                                )
                                .await?,
                                "absolute",
                                Args::default(),
                            )
                            .await?,
                        "parent.parent",
                    )
                    .await?]),
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        let owned = op(
            world,
            Op::Add,
            &lineage,
            &list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &victims).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18] = unpack(world, &thing_16).await?;
                    let proc_2 = part_17;
                    let cwd_path_2 = part_18;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_constants_scratch:_owned_by_hermes",
                                Args::new([proc_2.clone(), registered.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_14.push(Val::tuple([proc_2.clone(), cwd_path_2.clone()]));
                }
                all_14
            }),
        )
        .await?;
        let mut entry = Val::None;
        let mut name = Val::None;
        let mut each_19 = Each::of(world, &owned).await?;
        while let Some(thing_20) = each_19.next(world).await? {
            let [part_21, part_22] = unpack(world, &thing_20).await?;
            proc = part_21;
            cwd_path = part_22;
            let mut each_23 = Each::of(
                world,
                &list({
                    let mut all_25 = Vec::new();
                    let mut each_26 = Each::of(world, &doomed).await?;
                    while let Some(thing_27) = each_26.next(world).await? {
                        let e = thing_27;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_constants_scratch:_under",
                                    Args::new([
                                        cwd_path.clone(),
                                        call(
                                            world,
                                            "posixpath:realpath",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([e.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_25.push(e.clone());
                    }
                    all_25
                }),
            )
            .await?;
            while let Some(thing_24) = each_23.next(world).await? {
                entry = thing_24;
                world
                    .call(&doomed, "remove", Args::new([entry.clone()]))
                    .await?;
                let mut done_28 = block(async {
                    name = world.call(&proc, "name", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_29) = &done_28 {
                    let error_29 = error_29.clone();
                    if takes(
                        world,
                        &error_29,
                        &Val::tuple([
                            world.get(&psutil, "Error").await?,
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?
                    {
                        done_28 = block(async {
                            name = text("?");
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_28? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                world.call(&audit, "info", Args::new([text("scratch prune: kept %r — live Hermes process pid=%d (%r) works inside"), call(world, "os:fspath", Args::new([entry.clone()])).await?, world.get(&proc, "pid").await?, name.clone()])).await?;
            }
        }
        victims = list({
            let mut all_30 = Vec::new();
            let mut each_31 = Each::of(world, &victims).await?;
            while let Some(thing_32) = each_31.next(world).await? {
                let [part_33, part_34] = unpack(world, &thing_32).await?;
                let proc_2 = part_33;
                let cwd_path_2 = part_34;
                if !((!contains(
                    world,
                    &owned,
                    &Val::tuple([proc_2.clone(), cwd_path_2.clone()]),
                )
                .await?)
                    && (world
                        .is_true(
                            &call(
                                world,
                                "hermes_constants_scratch:_entry_gone",
                                Args::new([cwd_path_2.clone(), root.clone()]),
                            )
                            .await?,
                        )
                        .await?
                        || {
                            let mut found_35 = false;
                            let mut each_37 = Each::of(world, &doomed).await?;
                            'search_36: while let Some(thing_38) = each_37.next(world).await? {
                                let e = thing_38;
                                if (world
                                    .is_true(
                                        &call(
                                            world,
                                            "hermes_constants_scratch:_under",
                                            Args::new([
                                                cwd_path_2.clone(),
                                                call(
                                                    world,
                                                    "posixpath:realpath",
                                                    Args::new([call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([e.clone()]),
                                                    )
                                                    .await?]),
                                                )
                                                .await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?)
                                {
                                    found_35 = true;
                                    break 'search_36;
                                }
                            }
                            found_35
                        }))
                {
                    continue;
                }
                all_30.push(Val::tuple([proc_2.clone(), cwd_path_2.clone()]));
            }
            all_30
        });
        if !world.is_true(&victims).await? {
            return Ok(Val::Int(0));
        }
        let mut each_39 = Each::of(world, &victims).await?;
        while let Some(thing_40) = each_39.next(world).await? {
            let [part_41, part_42] = unpack(world, &thing_40).await?;
            proc = part_41;
            cwd_path = part_42;
            let mut done_43 = block(async {
                name = world.call(&proc, "name", Args::default()).await?;
                world.call(&proc, "terminate", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_44) = &done_43 {
                let error_44 = error_44.clone();
                if takes(
                    world,
                    &error_44,
                    &Val::tuple([
                        world.get(&psutil, "Error").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_43 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_43? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(
                    &audit,
                    "info",
                    Args::new([
                        text("scratch prune: sent TERM pid=%d name=%r cwd=%r"),
                        world.get(&proc, "pid").await?,
                        name.clone(),
                        cwd_path.clone(),
                    ]),
                )
                .await?;
        }
        let [part_50, part_51] = unpack(
            world,
            &world
                .call(
                    &psutil,
                    "wait_procs",
                    Args::new([list({
                        let mut all_45 = Vec::new();
                        let mut each_46 = Each::of(world, &victims).await?;
                        while let Some(thing_47) = each_46.next(world).await? {
                            let [part_48, part_49] = unpack(world, &thing_47).await?;
                            let proc_2 = part_48;
                            let _unused = part_49;
                            all_45.push(proc_2.clone());
                        }
                        all_45
                    })])
                    .with(
                        "timeout",
                        world
                            .look_up("hermes_constants_scratch:_REAP_GRACE_SECONDS")
                            .await?,
                    ),
                )
                .await?,
        )
        .await?;
        let _unused = part_50;
        let alive = part_51;
        let mut each_52 = Each::of(world, &alive).await?;
        while let Some(thing_53) = each_52.next(world).await? {
            proc = thing_53;
            let mut done_54 = block(async {
                if equal(
                    world,
                    &world.call(&proc, "status", Args::default()).await?,
                    &world.get(&psutil, "STATUS_ZOMBIE").await?,
                )
                .await?
                {
                    return Ok(Flow::Continue);
                }
                world.call(&proc, "kill", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_55) = &done_54 {
                let error_55 = error_55.clone();
                if takes(
                    world,
                    &error_55,
                    &Val::tuple([
                        world.get(&psutil, "Error").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_54 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_54? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(
                    &audit,
                    "info",
                    Args::new([
                        text("scratch prune: sent KILL pid=%d (still running after TERM)"),
                        world.get(&proc, "pid").await?,
                    ]),
                )
                .await?;
        }
        world
            .call(
                &world.look_up("hermes_constants_scratch:logger").await?,
                "info",
                Args::new([
                    text("scratch prune: reaped %d process(es) rooted in pruned entries"),
                    call(world, "builtins:len", Args::new([victims.clone()])).await?,
                ]),
            )
            .await?;
        call(world, "builtins:len", Args::new([victims.clone()])).await
    })
}

/// `hermes_constants_scratch:_linked_worktree_repos`
fn linked_worktree_repos(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let repos = call(world, "builtins:set", Args::default()).await?;
        let stack = list(vec![Val::tuple([
            call(world, "builtins:str", Args::new([entry.clone()])).await?,
            Val::Int(0),
        ])]);
        let mut it = Val::None;
        let mut child = Val::None;
        let mut line = Val::None;
        let mut gitdir = Val::None;
        while world.is_true(&stack).await? {
            let [part_1, part_2] =
                unpack(world, &world.call(&stack, "pop", Args::default()).await?).await?;
            let current = part_1;
            let depth = part_2;
            let mut done_3 = block(async {
                let scope_4 = call(world, "os:scandir", Args::new([current.clone()])).await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    it = entered_6;
                    let mut each_7 = Each::of(world, &it).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        child = thing_8;
                        if (equal(world, &world.get(&child, "name").await?, &text(".git")).await?)
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &child,
                                            "is_file",
                                            Args::default()
                                                .with("follow_symlinks", Val::Bool(false)),
                                        )
                                        .await?,
                                )
                                .await?
                        {
                            let mut done_9 = block(async {
                                line = world
                                    .call(
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "hermes_constants_scratch:Path",
                                                    Args::new([world.get(&child, "path").await?]),
                                                )
                                                .await?,
                                                "read_text",
                                                Args::default()
                                                    .with("encoding", text("utf-8-sig"))
                                                    .with("errors", text("replace")),
                                            )
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_10) = &done_9 {
                                let error_10 = error_10.clone();
                                if takes(world, &error_10, &world.name("builtins:OSError")?).await?
                                {
                                    done_9 = block(async {
                                        return Ok(Flow::Continue);
                                    })
                                    .await;
                                }
                            }
                            match done_9? {
                                Flow::Next => {}
                                flow @ Flow::Return(_) => return Ok(flow),
                                Flow::Break => break,
                                Flow::Continue => continue,
                            }
                            if world
                                .is_true(
                                    &world
                                        .call(&line, "startswith", Args::new([text("gitdir:")]))
                                        .await?,
                                )
                                .await?
                            {
                                gitdir = call(
                                    world,
                                    "hermes_constants_scratch:Path",
                                    Args::new([world
                                        .call(
                                            &item(
                                                world,
                                                &line,
                                                &slice(
                                                    world,
                                                    call(
                                                        world,
                                                        "builtins:len",
                                                        Args::new([text("gitdir:")]),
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
                                        .await?]),
                                )
                                .await?;
                                if (equal(
                                    world,
                                    &world.get(&gitdir, "parent.name").await?,
                                    &text("worktrees"),
                                )
                                .await?)
                                    && (equal(
                                        world,
                                        &world.get(&gitdir, "parent.parent.name").await?,
                                        &text(".git"),
                                    )
                                    .await?)
                                {
                                    world
                                        .call(
                                            &repos,
                                            "add",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([world
                                                    .get(&gitdir, "parent.parent.parent")
                                                    .await?]),
                                            )
                                            .await?]),
                                        )
                                        .await?;
                                }
                            }
                        } else if world
                            .is_true(
                                &world
                                    .call(
                                        &child,
                                        "is_dir",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                            )
                            .await?
                            && (ordered(
                                world,
                                &depth,
                                &world
                                    .look_up("hermes_constants_scratch:_GIT_FILE_MAX_DEPTH")
                                    .await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?)
                            && (!contains(
                                world,
                                &Val::tuple([text("node_modules"), text(".venv"), text("venv")]),
                                &world.get(&child, "name").await?,
                            )
                            .await?)
                        {
                            world
                                .call(
                                    &stack,
                                    "append",
                                    Args::new([Val::tuple([
                                        world.get(&child, "path").await?,
                                        op(world, Op::Add, &depth, &Val::Int(1)).await?,
                                    ])]),
                                )
                                .await?;
                        }
                    }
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
            if let Err(error_11) = &done_3 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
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
        Ok(repos.clone())
    })
}

/// `hermes_constants_scratch:release_git_worktrees`
fn release_git_worktrees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repos = locals.take("repos");
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:sorted", Args::new([repos.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let repo = thing_2;
            if !(world
                .is_true(&call(world, "posixpath:isdir", Args::new([repo.clone()])).await?)
                .await?)
            {
                continue;
            }
            let mut done_3 = block(async {
                call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("git"),
                        text("-C"),
                        repo.clone(),
                        text("worktree"),
                        text("prune"),
                    ])])
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(15))
                    .with("check", Val::Bool(false)),
                )
                .await?;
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
                        world.look_up("subprocess:SubprocessError").await?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_constants_scratch:logger").await?,
                                "debug",
                                Args::new([
                                    text("git worktree prune in %s failed: %s"),
                                    repo.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_constants_scratch:prune_idle_entries`
fn prune_idle_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let max_idle_hours = locals.take("max_idle_hours");
        let skip_names = locals.take("skip_names");
        let log_file = locals.take("log_file");
        let audit = call(
            world,
            "hermes_constants_scratch:_open_prune_log",
            Args::new([log_file.clone()]),
        )
        .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_constants_scratch:_prune_idle_entries",
                    Args::new([
                        root.clone(),
                        max_idle_hours.clone(),
                        skip_names.clone(),
                        audit.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            if !is_same(
                &audit,
                &world.look_up("hermes_constants_scratch:logger").await?,
            ) {
                let mut each_3 = Each::of(world, &world.get(&audit, "handlers").await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let handler = thing_4;
                    world.call(&handler, "close", Args::default()).await?;
                }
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

/// `hermes_constants_scratch:_prune_idle_entries`
fn prune_idle_entries_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let max_idle_hours = locals.take("max_idle_hours");
        let mut skip_names = locals.take("skip_names");
        let audit = locals.take("audit");
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(world, Op::Mul, &max_idle_hours, &Val::Int(3600)).await?,
        )
        .await?;
        skip_names = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &skip_names,
                &world
                    .call(
                        &world.look_up("hermes_constants_scratch:stuck").await?,
                        "load_skips",
                        Args::new([root.clone()]),
                    )
                    .await?,
            )
            .await?,
            &set(
                world,
                vec![
                    world
                        .get(
                            &world.look_up("hermes_constants_scratch:stuck").await?,
                            "STUCK_STATE_NAME",
                        )
                        .await?,
                    world
                        .get(
                            &world.look_up("hermes_constants_scratch:stuck").await?,
                            "STUCK_LOCK_NAME",
                        )
                        .await?,
                ],
            )
            .await?,
        )
        .await?;
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = list({
                let mut all_2 = Vec::new();
                let mut each_3 =
                    Each::of(world, &world.call(&root, "iterdir", Args::default()).await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let e_2 = thing_4;
                    if !(!contains(world, &skip_names, &world.get(&e_2, "name").await?).await?) {
                        continue;
                    }
                    all_2.push(e_2.clone());
                }
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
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
        let doomed = list(vec![]);
        let mut state = Val::None;
        let mut each_6 = Each::of(world, &entries).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let e = thing_7;
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "hermes_constants_scratch:_scan_subtree",
                    Args::new([e.clone(), cutoff.clone()]),
                )
                .await?,
            )
            .await?;
            state = part_8;
            let denied_dir = part_9;
            if equal(
                world,
                &state,
                &world.look_up("hermes_constants_scratch:_IDLE").await?,
            )
            .await?
            {
                world
                    .call(&doomed, "append", Args::new([e.clone()]))
                    .await?;
            } else if !denied_dir.is_none()
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_constants_scratch:stuck").await?,
                                "tracking_supported",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world.look_up("hermes_constants_scratch:stuck").await?,
                        "record",
                        Args::new([
                            root.clone(),
                            e.clone(),
                            list(vec![denied_dir.clone()]),
                            audit.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        let mut exc = Val::None;
        let mut done_10 = block(async {
            call(
                world,
                "hermes_constants_scratch:reap_processes_rooted_in",
                Args::new([root.clone(), doomed.clone(), audit.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_11.clone());
                done_10 = block(async {
world.call(&audit, "info", Args::new([text("scratch prune: process check failed (%s: %r), nothing deleted this pass"), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?, call(world, "builtins:str", Args::new([exc.clone()])).await?])).await?;
return Ok(Flow::Return(Val::Int(0)));
}).await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&doomed).await? {
            return Ok(Val::Int(0));
        }
        let mut repos = call(world, "builtins:set", Args::default()).await?;
        let mut removed = Val::Int(0);
        let mut entry_gone = Val::None;
        let mut each_12 = Each::of(world, &doomed).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let entry = thing_13;
            if world
                .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                .await?
                && !(world
                    .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
                    .await?)
            {
                repos = change(
                    world,
                    Op::Or,
                    &repos,
                    &call(
                        world,
                        "hermes_constants_scratch:_linked_worktree_repos",
                        Args::new([entry.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
            let size = call(
                world,
                "hermes_constants_scratch:_tree_bytes",
                Args::new([entry.clone()]),
            )
            .await?;
            state = call(
                world,
                "hermes_constants_scratch:subtree_touch_state",
                Args::new([entry.clone(), cutoff.clone()]),
            )
            .await?;
            if !equal(
                world,
                &state,
                &world.look_up("hermes_constants_scratch:_IDLE").await?,
            )
            .await?
            {
                let mut done_14 = block(async {
                    call(world, "os:lstat", Args::new([entry.clone()])).await?;
                    entry_gone = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_15) = &done_14 {
                    let error_15 = error_15.clone();
                    if takes(world, &error_15, &world.name("builtins:FileNotFoundError")?).await? {
                        done_14 = block(async {
                            entry_gone = Val::Bool(true);
                            Ok(Flow::Next)
                        })
                        .await;
                    } else if takes(world, &error_15, &world.name("builtins:OSError")?).await? {
                        done_14 = block(async {
                            entry_gone = Val::Bool(false);
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_14? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world.is_true(&entry_gone).await? {
                    world
                        .call(
                            &audit,
                            "info",
                            Args::new([
                                text("scratch prune: entry %r vanished since selection"),
                                call(world, "os:fspath", Args::new([entry.clone()])).await?,
                            ]),
                        )
                        .await?;
                } else if equal(
                    world,
                    &state,
                    &world.look_up("hermes_constants_scratch:_TOUCHED").await?,
                )
                .await?
                {
                    world
                        .call(
                            &audit,
                            "info",
                            Args::new([
                                text("scratch prune: rescued %r — touched since selection, kept"),
                                call(world, "os:fspath", Args::new([entry.clone()])).await?,
                            ]),
                        )
                        .await?;
                } else {
                    world.call(&audit, "info", Args::new([text("scratch prune: kept %r — activity re-scan failed, left untouched"), call(world, "os:fspath", Args::new([entry.clone()])).await?])).await?;
                }
                continue;
            }
            let mut denied = list(vec![]);
            let mut done_16 = block(async {
                if world
                    .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                    .await?
                    && !(world
                        .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
                        .await?)
                {
                    denied = world
                        .call(
                            &world.look_up("hermes_constants_scratch:stuck").await?,
                            "rmtree_collecting_permission_errors",
                            Args::new([entry.clone()]),
                        )
                        .await?;
                } else {
                    world.call(&entry, "unlink", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_16 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_17.clone());
                    done_16 = block(async {
                        world
                            .call(
                                &audit,
                                "info",
                                Args::new([
                                    text("scratch prune: could not remove %r: %s"),
                                    call(world, "os:fspath", Args::new([entry.clone()])).await?,
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_16? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut done_18 = block(async {
                call(world, "os:lstat", Args::new([entry.clone()])).await?;
                if world.is_true(&denied).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_constants_scratch:stuck").await?,
                                    "tracking_supported",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &world.look_up("hermes_constants_scratch:stuck").await?,
                            "record",
                            Args::new([root.clone(), entry.clone(), denied.clone(), audit.clone()]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &audit,
                            "info",
                            Args::new([
                                text("scratch prune: could not fully remove %r"),
                                call(world, "os:fspath", Args::new([entry.clone()])).await?,
                            ]),
                        )
                        .await?;
                }
                return Ok(Flow::Continue);
            })
            .await;
            if let Err(error_19) = &done_18 {
                let error_19 = error_19.clone();
                if takes(world, &error_19, &world.name("builtins:FileNotFoundError")?).await? {
                    done_18 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_19, &world.name("builtins:OSError")?).await? {
                    done_18 = block(async {
                        world
                            .call(
                                &audit,
                                "info",
                                Args::new([
                                    text("scratch prune: could not confirm removal of %r"),
                                    call(world, "os:fspath", Args::new([entry.clone()])).await?,
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_18? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(
                    &audit,
                    "info",
                    Args::new([
                        text("scratch prune: removed %r (%d bytes)"),
                        call(world, "os:fspath", Args::new([entry.clone()])).await?,
                        size.clone(),
                    ]),
                )
                .await?;
            removed = change(world, Op::Add, &removed, &Val::Int(1)).await?;
        }
        call(
            world,
            "hermes_constants_scratch:release_git_worktrees",
            Args::new([repos.clone()]),
        )
        .await?;
        Ok(removed.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_constants_scratch:_PruneLogHandler.doRollover",
        prune_log_handler_do_rollover
    ),
    code!("hermes_constants_scratch:_open_prune_log", open_prune_log),
    code!("hermes_constants_scratch:_tree_bytes", tree_bytes),
    code!("hermes_constants_scratch:written_since", written_since),
    code!(
        "hermes_constants_scratch:subtree_touch_state",
        subtree_touch_state
    ),
    code!("hermes_constants_scratch:_scan_subtree", scan_subtree),
    code!(
        "hermes_constants_scratch:subtree_touched_since",
        subtree_touched_since
    ),
    code!("hermes_constants_scratch:_under", under),
    code!("hermes_constants_scratch:_entry_gone", entry_gone),
    code!("hermes_constants_scratch:_birth_stamp", birth_stamp),
    code!("hermes_constants_scratch:_same_birth", same_birth),
    code!(
        "hermes_constants_scratch:lineage_with_start_times",
        lineage_with_start_times
    ),
    code!("hermes_constants_scratch:_own_lineage", own_lineage),
    code!(
        "hermes_constants_scratch:_registered_live_pids",
        registered_live_pids
    ),
    code!("hermes_constants_scratch:_owned_by_hermes", owned_by_hermes),
    code!(
        "hermes_constants_scratch:reap_processes_rooted_in",
        reap_processes_rooted_in
    ),
    code!(
        "hermes_constants_scratch:_linked_worktree_repos",
        linked_worktree_repos
    ),
    code!(
        "hermes_constants_scratch:release_git_worktrees",
        release_git_worktrees
    ),
    code!(
        "hermes_constants_scratch:prune_idle_entries",
        prune_idle_entries
    ),
    code!(
        "hermes_constants_scratch:_prune_idle_entries",
        prune_idle_entries_2
    ),
];
