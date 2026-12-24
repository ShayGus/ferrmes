//! `hermes_cli.kanban_db_workspace` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_workspace:_path_key`
fn path_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(if !path.is_none() {
            call(
                world,
                "unicodedata:normalize",
                Args::new([
                    text("NFC"),
                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                ]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.kanban_db_workspace:_git`
fn git(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        let filter_discovery_failed = world
            .look_up("hermes_cli._subprocess_compat:FILTER_DISCOVERY_FAILED")
            .await?;
        let workspace_git = world
            .look_up("hermes_cli._subprocess_compat:workspace_git")
            .await?;
        let guarded = world
            .call(
                &workspace_git,
                "__call__",
                Args::new([repo_root.clone()]).with(
                    "worktree_add",
                    Val::Bool(
                        equal(
                            world,
                            &item(
                                world,
                                &args_,
                                &slice(world, Val::None, Val::Int(2), Val::None).await?,
                            )
                            .await?,
                            &Val::tuple([text("worktree"), text("add")]),
                        )
                        .await?,
                    ),
                ),
            )
            .await?;
        if guarded.is_none() {
            return call(
                world,
                "subprocess:CompletedProcess",
                Args::new([
                    list({
                        let mut all_1 = Vec::new();
                        all_1.push(text("git"));
                        all_1.push(text("-C"));
                        all_1.push(
                            call(world, "builtins:str", Args::new([repo_root.clone()])).await?,
                        );
                        all_1.extend(world.items(&args_).await?);
                        all_1
                    }),
                    Val::Int(1),
                    text(""),
                    filter_discovery_failed.clone(),
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_db_workspace:run_git",
            Args::new([list({
                let mut all_2 = Vec::new();
                all_2.push(text("-C"));
                all_2.push(call(world, "builtins:str", Args::new([repo_root.clone()])).await?);
                all_2.extend(world.items(&args_).await?);
                all_2
            })])
            .with("cwd", Val::None)
            .with("env", item(world, &guarded, &Val::Int(1)).await?)
            .with("timeout", timeout.clone())
            .with("git", item(world, &guarded, &Val::Int(0)).await?),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_workspace:_has_active_children`
fn has_active_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                world
                                    .look_up("hermes_cli.kanban_db_workspace:_ACTIVE_CHILDREN_SQL")
                                    .await?,
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.kanban_db_workspace:_is_terminal_task`
fn is_terminal_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                world
                                    .look_up("hermes_cli.kanban_db_workspace:_TERMINAL_TASK_SQL")
                                    .await?,
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.kanban_db_workspace:_conn_uses_path`
fn conn_uses_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let key = locals.take("key");
        let exclude_task_id = locals.take("exclude_task_id");
        let mut rows = Val::None;
        if world.is_true(&exclude_task_id).await? {
            rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                world
                                    .look_up("hermes_cli.kanban_db_workspace:_OTHER_LIVE_PATHS_SQL")
                                    .await?,
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
        } else {
            rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([world
                                .look_up("hermes_cli.kanban_db_workspace:_ANY_LIVE_PATHS_SQL")
                                .await?]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
        }
        let mut other_key = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let other = item(world, &row, &text("workspace_path")).await?;
            if !world.is_true(&other).await? {
                continue;
            }
            let mut done_3 = block(async {
                other_key = call(
                    world,
                    "hermes_cli.kanban_db_workspace:_path_key",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.kanban_db_workspace:Path",
                                        Args::new([other.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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
            if equal(world, &other_key, &key).await? {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.kanban_db_workspace:_sibling_board_db_files`
fn sibling_board_db_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let main_db_file = world
            .look_up("hermes_cli.kanban_db_connect:_main_db_file")
            .await?;
        let current_file = world
            .call(&main_db_file, "__call__", Args::new([conn.clone()]))
            .await?;
        let current = if world.is_true(&current_file).await? {
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:Path",
                        Args::new([current_file.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        };
        let candidates = list(vec![
            op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                        "kanban_home",
                        Args::default(),
                    )
                    .await?,
                &text("kanban.db"),
            )
            .await?,
        ]);
        let root = world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "boards_root",
                Args::default(),
            )
            .await?;
        if world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?
        {
            let mut each_1 =
                Each::of(world, &world.call(&root, "iterdir", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let child = thing_2;
                if world
                    .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &candidates,
                            "append",
                            Args::new([op(world, Op::Div, &child, &text("kanban.db")).await?]),
                        )
                        .await?;
                }
            }
        }
        let found = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_3 = Each::of(world, &candidates).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let path = thing_4;
            if !(world
                .is_true(&world.call(&path, "is_file", Args::default()).await?)
                .await?)
            {
                continue;
            }
            let resolved = world.call(&path, "resolve", Args::default()).await?;
            if !current.is_none() && (equal(world, &resolved, &current).await?) {
                continue;
            }
            if contains(world, &seen, &resolved).await? {
                continue;
            }
            world
                .call(&seen, "add", Args::new([resolved.clone()]))
                .await?;
            world
                .call(&found, "append", Args::new([resolved.clone()]))
                .await?;
        }
        Ok(found.clone())
    })
}

/// `hermes_cli.kanban_db_workspace:_other_board_uses_path`
fn other_board_uses_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_file = locals.take("db_file");
        let task_id = locals.take("task_id");
        let key = locals.take("key");
        let uri = op(
            world,
            Op::Add,
            &world.call(&db_file, "as_uri", Args::default()).await?,
            &text("?mode=ro"),
        )
        .await?;
        let other = call(
            world,
            "sqlite3:connect",
            Args::new([uri.clone()])
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(1.0)),
        )
        .await?;
        let done_1 = block(async {
            world
                .set(&other, "row_factory", world.look_up("sqlite3:Row").await?)
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db_workspace:_conn_uses_path",
                    Args::new([other.clone(), task_id.clone(), key.clone()])
                        .with("exclude_task_id", Val::Bool(false)),
                )
                .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            world.call(&other, "close", Args::default()).await?;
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

/// `hermes_cli.kanban_db_workspace:_workspace_in_use_by_other`
fn workspace_in_use_by_other(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let path = locals.take("path");
        let mut key = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            key = call(
                world,
                "hermes_cli.kanban_db_workspace:_path_key",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.kanban_db_workspace:Path",
                                    Args::new([path.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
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
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("Cannot resolve workspace %s for task %s: %s"),
                                path.clone(),
                                task_id.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("unknown")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&key).await? {
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:_conn_uses_path",
                        Args::new([conn.clone(), task_id.clone(), key.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(text("shared")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.look_up("sqlite3:Error").await?).await? {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("Cannot read live workspaces for task %s: %s"),
                                task_id.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("unknown")));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut siblings = Val::None;
        let mut done_5 = block(async {
            siblings = call(
                world,
                "hermes_cli.kanban_db_workspace:_sibling_board_db_files",
                Args::new([conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_6.clone());
                done_5 = block(async {
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("Cannot list kanban boards for task %s: %s"),
                                task_id.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("unknown")));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_7 = Each::of(world, &siblings).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let db_file = thing_8;
            let mut done_9 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_workspace:_other_board_uses_path",
                            Args::new([db_file.clone(), task_id.clone(), key.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(text("shared")));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.look_up("sqlite3:Error").await?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_10.clone());
                    done_9 = block(async {
                        world
                            .call(
                                &world
                                    .get(
                                        &world
                                            .look_up("hermes_cli.kanban_db_workspace:_kb")
                                            .await?,
                                        "_log",
                                    )
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Cannot read board db %s for task %s: %s"),
                                    db_file.clone(),
                                    task_id.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(text("unknown")));
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_workspace:_defer_shared_workspace_cleanup`
fn defer_shared_workspace_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let path = locals.take("path");
        let reason = call(
            world,
            "hermes_cli.kanban_db_workspace:_workspace_in_use_by_other",
            Args::new([conn.clone(), task_id.clone(), path.clone()]),
        )
        .await?;
        if reason.is_none() {
            return Ok(Val::Bool(false));
        }
        if equal(world, &reason, &text("shared")).await? {
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "warning", Args::new([text("Deferring workspace cleanup for task %s: %s is still used by another non-terminal task"), task_id.clone(), path.clone()])).await?;
        } else {
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "warning", Args::new([text("Deferring workspace cleanup for task %s: cannot tell whether another task still uses %s"), task_id.clone(), path.clone()])).await?;
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                    "_append_event",
                    Args::new([
                        conn.clone(),
                        task_id.clone(),
                        text("workspace_cleanup_deferred_shared"),
                        {
                            let new_2 = NewDict::default();
                            new_2.put(
                                text("path"),
                                call(world, "builtins:str", Args::new([path.clone()])).await?,
                            );
                            new_2.put(text("reason"), reason.clone());
                            new_2.done()
                        },
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_workspace:_defer_shared_worktree_cleanup`
fn defer_shared_worktree_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let path = locals.take("path");
        let wt = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:Path",
                    Args::new([path.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = world.call(&wt, "is_dir", Args::default()).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "hermes_cli.kanban_db_workspace:_is_linked_worktree_checkout",
                        Args::new([wt.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.kanban_db_workspace:_defer_shared_workspace_cleanup",
                            Args::new([conn.clone(), task_id.clone(), path.clone()]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.kanban_db_workspace:_lexical_path`
fn lexical_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "hermes_cli.kanban_db_workspace:Path",
            Args::new([call(
                world,
                "hermes_cli.kanban_db_workspace:_path_key",
                Args::new([call(world, "posixpath:abspath", Args::new([path.clone()])).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_workspace:_managed_scratch_path_info`
fn managed_scratch_path_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let mut p_abs = Val::None;
        let mut done_1 = block(async {
            p_abs = world
                .call(
                    &p,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let p_lex = call(
            world,
            "hermes_cli.kanban_db_workspace:_lexical_path",
            Args::new([p.clone()]),
        )
        .await?;
        let roots = Shared::of(list(vec![]));
        let add_root = world.closure(
            "hermes_cli.kanban_db_workspace:_managed_scratch_path_info.<locals>._add_root",
            &[],
            managed_scratch_path_info_add_root,
            vec![
                Param {
                    name: "anchor",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "anchor_real",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "parts",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "board",
                    kind: "",
                    default: None,
                },
            ],
            &[("roots", &roots)],
        );
        let override_ = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_KANBAN_WORKSPACES_ROOT"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&override_).await? {
            let override_root = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:Path",
                        Args::new([override_.clone()]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let override_parent = world.get(&override_root, "parent").await?;
                world
                    .call(
                        &add_root,
                        "__call__",
                        Args::new([
                            override_parent.clone(),
                            world
                                .call(
                                    &override_parent,
                                    "resolve",
                                    Args::default().with("strict", Val::Bool(false)),
                                )
                                .await?,
                            Val::tuple([world.get(&override_root, "name").await?]),
                            Val::None,
                        ]),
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
        }
        let mut home = Val::None;
        let mut home_real = Val::None;
        let mut done_5 = block(async {
            home = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                    "kanban_home",
                    Args::default(),
                )
                .await?;
            home_real = world
                .call(
                    &home,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_5 = block(async {
                    home = Val::None;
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
        if !home.is_none() {
            world
                .call(
                    &add_root,
                    "__call__",
                    Args::new([
                        home.clone(),
                        home_real.clone(),
                        Val::tuple([text("kanban"), text("workspaces")]),
                        world
                            .get(
                                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                "DEFAULT_BOARD",
                            )
                            .await?,
                    ]),
                )
                .await?;
            let mut entries = list(vec![]);
            let scope_7 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                entries = call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &op(world, Op::Div, &home, &text("kanban")).await?,
                                        &text("boards"),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default().with("strict", Val::Bool(false)),
                                )
                                .await?,
                            "iterdir",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let mut each_9 = Each::of(world, &entries).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let entry = thing_10;
                let scope_11 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    if world
                        .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(
                                &add_root,
                                "__call__",
                                Args::new([
                                    home.clone(),
                                    home_real.clone(),
                                    Val::tuple([
                                        text("kanban"),
                                        text("boards"),
                                        world.get(&entry, "name").await?,
                                        text("workspaces"),
                                    ]),
                                    world.get(&entry, "name").await?,
                                ]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        let mut each_13 = Each::of(world, &roots.get()).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16, part_17] = unpack(world, &thing_14).await?;
            let root = part_15;
            let lexical_roots = part_16;
            let board = part_17;
            if equal(world, &p_abs, &root).await? {
                continue;
            }
            let mut done_18 = block(async {
                if world
                    .is_true(
                        &world
                            .call(&p_abs, "is_relative_to", Args::new([root.clone()]))
                            .await?,
                    )
                    .await?
                    && {
                        let mut found_19 = false;
                        let mut each_21 = Each::of(world, &lexical_roots).await?;
                        'search_20: while let Some(thing_22) = each_21.next(world).await? {
                            let lex = thing_22;
                            if (!equal(world, &p_lex, &lex).await?)
                                && world
                                    .is_true(
                                        &world
                                            .call(
                                                &p_lex,
                                                "is_relative_to",
                                                Args::new([lex.clone()]),
                                            )
                                            .await?,
                                    )
                                    .await?
                            {
                                found_19 = true;
                                break 'search_20;
                            }
                        }
                        found_19
                    }
                {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(true), board.clone()])));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_23) = &done_18 {
                let error_23 = error_23.clone();
                if takes(world, &error_23, &world.name("builtins:ValueError")?).await? {
                    done_18 = block(async {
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
        }
        Ok(Val::tuple([Val::Bool(false), Val::None]))
    })
}

/// `hermes_cli.kanban_db_workspace:_managed_scratch_path_info.<locals>._add_root`
fn managed_scratch_path_info_add_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let anchor = locals.take("anchor");
        let anchor_real = locals.take("anchor_real");
        let parts = locals.take("parts");
        let board = locals.take("board");
        let roots = locals.shared("roots");
        let root = world
            .call(
                &anchor,
                "joinpath",
                Args::default().all(&parts, world).await?,
            )
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &roots.get(),
                    "append",
                    Args::new([Val::tuple([
                        world
                            .call(
                                &root,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
                            )
                            .await?,
                        Val::tuple([
                            call(
                                world,
                                "hermes_cli.kanban_db_workspace:_lexical_path",
                                Args::new([root.clone()]),
                            )
                            .await?,
                            call(
                                world,
                                "hermes_cli.kanban_db_workspace:_lexical_path",
                                Args::new([world
                                    .call(
                                        &anchor_real,
                                        "joinpath",
                                        Args::default().all(&parts, world).await?,
                                    )
                                    .await?]),
                            )
                            .await?,
                        ]),
                        board.clone(),
                    ])]),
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

/// `hermes_cli.kanban_db_workspace:_scratch_workspace`
fn scratch_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT workspace_kind, workspace_path FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !world.is_true(&row).await?
            || (!equal(
                world,
                &item(world, &row, &text("workspace_kind")).await?,
                &text("scratch"),
            )
            .await?)
            || !(world
                .is_true(&item(world, &row, &text("workspace_path")).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:Path",
                    Args::new([item(world, &row, &text("workspace_path")).await?]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_workspace:_is_managed_scratch_path`
fn is_managed_scratch_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        item(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_workspace:_managed_scratch_path_info",
                Args::new([p.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_workspace:_cleanup_workspace`
fn cleanup_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut done_1 = block(async {
let row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("hermes_cli.kanban_db_workspace:_WORKSPACE_ROW_SQL").await?, Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if !world.is_true(&row).await? {
return Ok(Flow::Return(Val::None));
}
let kind = item(world, &row, &text("workspace_kind")).await?;
let path = item(world, &row, &text("workspace_path")).await?;
if (!contains(world, &world.look_up("hermes_cli.kanban_db_workspace:_REMOVABLE_KINDS").await?, &kind).await?) || !world.is_true(&path).await? {
call(world, "hermes_cli.kanban_db_workspace:_try_cleanup_parent_workspaces", Args::new([conn.clone(), task_id.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
if world.is_true(&call(world, "hermes_cli.kanban_db_workspace:_has_active_children", Args::new([conn.clone(), task_id.clone()])).await?).await? {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "debug", Args::new([text("Deferring %s workspace cleanup for task %s: active children still need workspace at %s"), kind.clone(), task_id.clone(), path.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
if equal(world, &kind, &text("worktree")).await? {
call(world, "hermes_cli.kanban_db_workspace:_cleanup_worker_tmux", Args::new([conn.clone(), task_id.clone()])).await?;
if !(world.is_true(&call(world, "hermes_cli.kanban_db_workspace:_defer_shared_worktree_cleanup", Args::new([conn.clone(), task_id.clone(), path.clone()])).await?).await?) {
call(world, "hermes_cli.kanban_db_workspace:_cleanup_worktree_workspace", Args::new([task_id.clone(), path.clone(), item(world, &row, &text("branch_name")).await?])).await?;
}
call(world, "hermes_cli.kanban_db_workspace:_try_cleanup_parent_workspaces", Args::new([conn.clone(), task_id.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
let wp = call(world, "hermes_cli.kanban_db_workspace:Path", Args::new([path.clone()])).await?;
if world.is_true(&world.call(&wp, "is_dir", Args::default()).await?).await? {
if world.is_true(&call(world, "hermes_cli.kanban_db_workspace:_is_managed_scratch_path", Args::new([wp.clone()])).await?).await? {
if !(world.is_true(&call(world, "hermes_cli.kanban_db_workspace:_defer_shared_workspace_cleanup", Args::new([conn.clone(), task_id.clone(), path.clone()])).await?).await?) {
call(world, "hermes_cli.kanban_db_workspace:release_lsp_clients", Args::new([call(world, "builtins:str", Args::new([wp.clone()])).await?])).await?;
call(world, "shutil:rmtree", Args::new([wp.clone()]).with("ignore_errors", Val::Bool(true))).await?;
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "debug", Args::new([text("Removed scratch workspace: %s"), wp.clone()])).await?;
}
}
else {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "warning", Args::new([text("Refusing to remove out-of-scratch workspace for task %s: %s (workspace_kind='scratch' but path is outside any kanban-managed workspaces root)"), task_id.clone(), wp.clone()])).await?;
}
}
call(world, "hermes_cli.kanban_db_workspace:_cleanup_worker_tmux", Args::new([conn.clone(), task_id.clone()])).await?;
call(world, "hermes_cli.kanban_db_workspace:_try_cleanup_parent_workspaces", Args::new([conn.clone(), task_id.clone()])).await?;
Ok(Flow::Next)
}).await;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_workspace:_cleanup_worktree_workspace`
fn cleanup_worktree_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let path = locals.take("path");
        let branch_name = locals.take("branch_name");
        let mut worktree_has_unpushed_commits = Val::None;
        let mut worktree_is_dirty = Val::None;
        let mut done_1 = block(async {
            worktree_has_unpushed_commits = world
                .look_up("hermes_cli.worktree_ops:_worktree_has_unpushed_commits")
                .await?;
            worktree_is_dirty = world
                .look_up("hermes_cli.worktree_ops:_worktree_is_dirty")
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
        let mut done_3 = block(async {
let wp = world.call(&call(world, "hermes_cli.kanban_db_workspace:Path", Args::new([path.clone()])).await?, "expanduser", Args::default()).await?;
if !(world.is_true(&world.call(&wp, "is_dir", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let common = call(world, "hermes_cli.kanban_db_workspace:_git_common_dir", Args::new([wp.clone()])).await?;
if common.is_none() || (!equal(world, &world.get(&common, "name").await?, &text(".git")).await?) {
return Ok(Flow::Return(Val::None));
}
let repo_root = world.get(&common, "parent").await?;
if equal(world, &call(world, "hermes_cli.kanban_db_workspace:_path_key", Args::new([world.call(&wp, "resolve", Args::default().with("strict", Val::Bool(false))).await?])).await?, &call(world, "hermes_cli.kanban_db_workspace:_path_key", Args::new([world.call(&repo_root, "resolve", Args::default().with("strict", Val::Bool(false))).await?])).await?).await? {
return Ok(Flow::Return(Val::None));
}
if world.is_true(&world.call(&worktree_is_dirty, "__call__", Args::new([call(world, "builtins:str", Args::new([wp.clone()])).await?, call(world, "builtins:str", Args::new([repo_root.clone()])).await?])).await?).await? || world.is_true(&world.call(&worktree_has_unpushed_commits, "__call__", Args::new([call(world, "builtins:str", Args::new([wp.clone()])).await?])).await?).await? {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "info", Args::new([text("Preserving worktree for task %s: dirty or unpushed work at %s"), task_id.clone(), wp.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
let worktree_path = world.call(&wp, "resolve", Args::default().with("strict", Val::Bool(false))).await?;
let mut cwd = Val::None;
let mut done_4 = block(async {
cwd = world.call(&world.call(&world.look_up("hermes_cli.kanban_db_workspace:Path").await?, "cwd", Args::default()).await?, "resolve", Args::default().with("strict", Val::Bool(false))).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
done_4 = block(async {
cwd = Val::None;
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if cwd.is_none() || (equal(world, &cwd, &worktree_path).await?) || world.is_true(&world.call(&cwd, "is_relative_to", Args::new([worktree_path.clone()])).await?).await? {
let mut done_6 = block(async {
call(world, "os:chdir", Args::new([repo_root.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
let exc = Val::from(error_7.clone());
done_6 = block(async {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "warning", Args::new([text("Preserving worktree for task %s: cannot leave %s for %s: %s"), task_id.clone(), { let first_8 = cwd.clone();
if world.is_true(&first_8).await? { first_8 } else { text("<deleted cwd>") } }, repo_root.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
call(world, "hermes_cli.kanban_db_workspace:release_lsp_clients", Args::new([call(world, "builtins:str", Args::new([worktree_path.clone()])).await?])).await?;
let mut result = call(world, "hermes_cli.kanban_db_workspace:_git", Args::new([repo_root.clone(), text("worktree"), text("remove"), call(world, "builtins:str", Args::new([wp.clone()])).await?]).with("timeout", Val::Int(60))).await?;
if !equal(world, &world.get(&result, "returncode").await?, &Val::Int(0)).await? {
call(world, "time:sleep", Args::new([Val::Float(0.1)])).await?;
result = call(world, "hermes_cli.kanban_db_workspace:_git", Args::new([repo_root.clone(), text("worktree"), text("remove"), call(world, "builtins:str", Args::new([wp.clone()])).await?]).with("timeout", Val::Int(60))).await?;
}
if !equal(world, &world.get(&result, "returncode").await?, &Val::Int(0)).await? {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "warning", Args::new([text("git worktree remove failed for task %s at %s: %s"), task_id.clone(), wp.clone(), world.call(&{ let first_10 = world.get(&result, "stderr").await?;
if world.is_true(&first_10).await? { first_10 } else { { let first_9 = world.get(&result, "stdout").await?;
if world.is_true(&first_9).await? { first_9 } else { text("") } } } }, "strip", Args::default()).await?])).await?;
return Ok(Flow::Return(Val::None));
}
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_workspace:_kb").await?, "_log").await?, "debug", Args::new([text("Removed worktree workspace: %s"), wp.clone()])).await?;
let branch = { let first_12 = world.call(&{ let first_13 = branch_name.clone();
if world.is_true(&first_13).await? { first_13 } else { text("") } }, "strip", Args::default()).await?;
if world.is_true(&first_12).await? { first_12 } else { { let mut shown_11 = String::new();
shown_11.push_str("wt/");
shown_11 += &shown(world, &task_id, ' ', "").await?;
Val::from(shown_11) } } };
if world.is_true(&world.call(&branch, "startswith", Args::new([text("wt/")])).await?).await? {
call(world, "hermes_cli.kanban_db_workspace:_git", Args::new([repo_root.clone(), text("branch"), text("-D"), branch.clone()]).with("timeout", Val::Int(30))).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_14) = &done_3 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.kanban_db_workspace:_try_cleanup_parent_workspaces`
fn try_cleanup_parent_workspaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut done_1 = block(async {
            let parents = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT parent_id FROM task_links WHERE child_id = ?"),
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            let mut each_2 = Each::of(world, &parents).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4] = unpack(world, &thing_3).await?;
                let parent_id = part_4;
                let row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    world
                                        .look_up(
                                            "hermes_cli.kanban_db_workspace:_WORKSPACE_ROW_SQL",
                                        )
                                        .await?,
                                    Val::tuple([parent_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if !world.is_true(&row).await?
                    || (!contains(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_db_workspace:_REMOVABLE_KINDS")
                            .await?,
                        &item(world, &row, &text("workspace_kind")).await?,
                    )
                    .await?)
                    || !(world
                        .is_true(&item(world, &row, &text("workspace_path")).await?)
                        .await?)
                    || !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:_is_terminal_task",
                                Args::new([conn.clone(), parent_id.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    || world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:_has_active_children",
                                Args::new([conn.clone(), parent_id.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    continue;
                }
                let ws_path = item(world, &row, &text("workspace_path")).await?;
                if equal(
                    world,
                    &item(world, &row, &text("workspace_kind")).await?,
                    &text("worktree"),
                )
                .await?
                {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:_defer_shared_worktree_cleanup",
                                Args::new([conn.clone(), parent_id.clone(), ws_path.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        continue;
                    }
                    call(
                        world,
                        "hermes_cli.kanban_db_workspace:_cleanup_worktree_workspace",
                        Args::new([
                            parent_id.clone(),
                            ws_path.clone(),
                            item(world, &row, &text("branch_name")).await?,
                        ]),
                    )
                    .await?;
                    continue;
                }
                let wp = call(
                    world,
                    "hermes_cli.kanban_db_workspace:Path",
                    Args::new([ws_path.clone()]),
                )
                .await?;
                if !(world
                    .is_true(&world.call(&wp, "is_dir", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_workspace:_is_managed_scratch_path",
                            Args::new([wp.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:_defer_shared_workspace_cleanup",
                                Args::new([conn.clone(), parent_id.clone(), ws_path.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        continue;
                    }
                    call(
                        world,
                        "hermes_cli.kanban_db_workspace:release_lsp_clients",
                        Args::new([call(world, "builtins:str", Args::new([wp.clone()])).await?]),
                    )
                    .await?;
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([wp.clone()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?;
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "debug",
                            Args::new([
                                text("Deferred cleanup: removed parent %s scratch workspace: %s"),
                                parent_id.clone(),
                                wp.clone(),
                            ]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.kanban_db_workspace:_cleanup_worker_tmux`
fn cleanup_worker_tmux(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT assignee FROM tasks WHERE id = ?"),
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&row).await?
                || !(world
                    .is_true(&item(world, &row, &text("assignee")).await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let session = {
                let mut shown_2 = String::new();
                shown_2.push_str("swarm-");
                shown_2 +=
                    &shown(world, &item(world, &row, &text("assignee")).await?, ' ', "").await?;
                Val::from(shown_2)
            };
            let out = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    text("tmux"),
                    text("list-panes"),
                    text("-t"),
                    session.clone(),
                    text("-F"),
                    text("#{pane_dead}"),
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(5))
                .with("check", Val::Bool(false)),
            )
            .await?;
            if equal(
                world,
                &world
                    .call(&world.get(&out, "stdout").await?, "strip", Args::default())
                    .await?,
                &text("1"),
            )
            .await?
            {
                call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("tmux"),
                        text("kill-session"),
                        text("-t"),
                        session.clone(),
                    ])])
                    .with("capture_output", Val::Bool(true))
                    .with("timeout", Val::Int(5))
                    .with("check", Val::Bool(false)),
                )
                .await?;
                world
                    .call(
                        &world
                            .get(
                                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                                "_log",
                            )
                            .await?,
                        "debug",
                        Args::new([text("Killed stale tmux session: %s"), session.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.kanban_db_workspace:_scratch_tip_sentinel_path`
fn scratch_tip_sentinel_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &world
                .call(
                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                    "kanban_home",
                    Args::default(),
                )
                .await?,
            &world
                .look_up("hermes_cli.kanban_db_workspace:_SCRATCH_TIP_SENTINEL_NAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_db_workspace:_scratch_tip_shown`
fn scratch_tip_shown(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.kanban_db_workspace:_scratch_tip_sentinel_path",
                            Args::default(),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            ));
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

/// `hermes_cli.kanban_db_workspace:_mark_scratch_tip_shown`
fn mark_scratch_tip_shown(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let path = call(
                world,
                "hermes_cli.kanban_db_workspace:_scratch_tip_sentinel_path",
                Args::default(),
            )
            .await?;
            world
                .call(
                    &world.get(&path, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &path,
                    "touch",
                    Args::default().with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.kanban_db_workspace:_maybe_emit_scratch_tip`
fn maybe_emit_scratch_tip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let workspace_kind = locals.take("workspace_kind");
        if (!equal(
            world,
            &{
                let first_1 = workspace_kind.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("scratch")
                }
            },
            &text("scratch"),
        )
        .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:_scratch_tip_shown",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            world
                .call(
                    &world
                        .get(
                            &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                            "_log",
                        )
                        .await?,
                    "warning",
                    Args::new([
                        text("kanban: %s (task %s)"),
                        world
                            .look_up("hermes_cli.kanban_db_workspace:_SCRATCH_TIP_MESSAGE")
                            .await?,
                        task_id.clone(),
                    ]),
                )
                .await?;
            let scope_3 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                    "write_txn",
                    Args::new([conn.clone()]),
                )
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                        "_append_event",
                        Args::new([
                            conn.clone(),
                            task_id.clone(),
                            text("tip_scratch_workspace"),
                            {
                                let new_5 = NewDict::default();
                                new_5.put(
                                    text("message"),
                                    world
                                        .look_up(
                                            "hermes_cli.kanban_db_workspace:_SCRATCH_TIP_MESSAGE",
                                        )
                                        .await?,
                                );
                                new_5.done()
                            },
                        ]),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        let end_7 = block(async {
            call(
                world,
                "hermes_cli.kanban_db_workspace:_mark_scratch_tip_shown",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_workspace:_git_toplevel`
fn git_toplevel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let out = world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "_git_out",
                Args::new([path.clone(), text("rev-parse"), text("--show-toplevel")]),
            )
            .await?;
        if out.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.kanban_db_workspace:Path",
                                    Args::new([out.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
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
                        world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.kanban_db_workspace:Path",
                                    Args::new([out.clone()]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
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

/// `hermes_cli.kanban_db_workspace:_git_branch_exists`
fn git_branch_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let branch_name = locals.take("branch_name");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "hermes_cli.kanban_db_workspace:_git",
                Args::new([repo_root.clone(), text("show-ref"), text("--verify"), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("refs/heads/");
                    shown_2 += &shown(world, &branch_name, ' ', "").await?;
                    Val::from(shown_2)
                }])
                .with("timeout", Val::Int(30)),
            )
            .await?;
            Ok(Flow::Next)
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
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_db_workspace:_git_abs_path`
fn git_abs_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let flag = locals.take("flag");
        let out = world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "_git_out",
                Args::new([
                    path.clone(),
                    text("rev-parse"),
                    text("--path-format=absolute"),
                    flag.clone(),
                ]),
            )
            .await?;
        Ok(if world.is_true(&out).await? {
            world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:Path",
                                Args::new([out.clone()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db_workspace:_git_common_dir`
fn git_common_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "hermes_cli.kanban_db_workspace:_git_abs_path",
            Args::new([path.clone(), text("--git-common-dir")]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_workspace:_git_current_branch`
fn git_current_branch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "_git_out",
                Args::new([path.clone(), text("branch"), text("--show-current")]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_workspace:_is_linked_worktree_checkout`
fn is_linked_worktree_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let out = world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "_git_out",
                Args::new([
                    path.clone(),
                    text("rev-parse"),
                    text("--path-format=absolute"),
                    text("--git-dir"),
                    text("--git-common-dir"),
                ]),
            )
            .await?;
        let lines = if world.is_true(&out).await? {
            world.call(&out, "splitlines", Args::default()).await?
        } else {
            list(vec![])
        };
        Ok(Val::Bool(
            (equal(
                world,
                &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                &Val::Int(2),
            )
            .await?)
                && (!equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:Path",
                                Args::new([item(world, &lines, &Val::Int(0)).await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_db_workspace:Path",
                                Args::new([item(world, &lines, &Val::Int(1)).await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.kanban_db_workspace:_nearest_existing_path`
fn nearest_existing_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut current = path.clone();
        while !(world
            .is_true(&world.call(&current, "exists", Args::default()).await?)
            .await?)
            && (!equal(world, &current, &world.get(&current, "parent").await?).await?)
        {
            current = world.get(&current, "parent").await?;
        }
        Ok(current.clone())
    })
}

/// `hermes_cli.kanban_db_workspace:_repo_root_for_worktree_target`
fn repo_root_for_worktree_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut current = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_nearest_existing_path",
                    Args::new([path.clone()]),
                )
                .await?,
                "resolve",
                Args::default().with("strict", Val::Bool(false)),
            )
            .await?;
        loop {
            let repo_root = call(
                world,
                "hermes_cli.kanban_db_workspace:_git_toplevel",
                Args::new([current.clone()]),
            )
            .await?;
            if !repo_root.is_none() {
                return Ok(repo_root.clone());
            }
            if equal(world, &current, &world.get(&current, "parent").await?).await? {
                return Ok(Val::None);
            }
            current = world.get(&current, "parent").await?;
        }
    })
}

/// `hermes_cli.kanban_db_workspace:_ensure_git_worktree`
fn ensure_git_worktree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let mut target = locals.take("target");
        let branch_name = locals.take("branch_name");
        target = world.call(&target, "expanduser", Args::default()).await?;
        let repo_common = call(
            world,
            "hermes_cli.kanban_db_workspace:_git_common_dir",
            Args::new([repo_root.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&target, "exists", Args::default()).await?)
            .await?
            && !repo_common.is_none()
            && (equal(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_path_key",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_db_workspace:_git_common_dir",
                        Args::new([target.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_path_key",
                    Args::new([repo_common.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&target, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let mut args_ = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_git_branch_exists",
                    Args::new([repo_root.clone(), branch_name.clone()]),
                )
                .await?,
            )
            .await?
        {
            args_ = list(vec![
                text("worktree"),
                text("add"),
                call(world, "builtins:str", Args::new([target.clone()])).await?,
                branch_name.clone(),
            ]);
        } else {
            args_ = list(vec![
                text("worktree"),
                text("add"),
                text("-b"),
                branch_name.clone(),
                call(world, "builtins:str", Args::new([target.clone()])).await?,
                text("HEAD"),
            ]);
        }
        let result = call(
            world,
            "hermes_cli.kanban_db_workspace:_git",
            Args::new([repo_root.clone()])
                .all(&args_, world)
                .await?
                .with("timeout", Val::Int(60)),
        )
        .await?;
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            let stderr = world
                .call(
                    &{
                        let first_2 = world.get(&result, "stderr").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 = world.get(&result, "stdout").await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("git worktree add failed for ");
                        shown_3 += &shown(world, &target, ' ', "").await?;
                        shown_3.push_str(" on branch ");
                        shown_3 += &shown(world, &branch_name, ' ', "").await?;
                        shown_3.push_str(": ");
                        shown_3 += &shown(world, &stderr, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_workspace:_anchored_worktree`
fn anchored_worktree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repo_root = locals.take("repo_root");
        let task_id = locals.take("task_id");
        let branch_name = locals.take("branch_name");
        let target = op(
            world,
            Op::Div,
            &op(world, Op::Div, &repo_root, &text(".worktrees")).await?,
            &task_id,
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db_workspace:_ensure_git_worktree",
            Args::new([repo_root.clone(), target.clone(), branch_name.clone()]),
        )
        .await?;
        Ok(Val::tuple([target.clone(), branch_name.clone()]))
    })
}

/// `hermes_cli.kanban_db_workspace:_resolve_worktree_workspace`
fn resolve_worktree_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let board = locals.take("board");
        let branch_name = {
            let first_2 = world
                .call(
                    &{
                        let first_3 = world.get(&task, "branch_name").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("wt/");
                    shown_1 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                    Val::from(shown_1)
                }
            }
        };
        let mut repo_root = Val::None;
        if !(world
            .is_true(&world.get(&task, "workspace_path").await?)
            .await?)
        {
            let board_slug = if world.is_true(&board).await? {
                board.clone()
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                        "get_current_board",
                        Args::default(),
                    )
                    .await?
            };
            let board_default = world
                .call(
                    &{
                        let first_4 = world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .look_up("hermes_cli.kanban_db_workspace:_kb")
                                            .await?,
                                        "read_board_metadata",
                                        Args::new([board_slug.clone()]),
                                    )
                                    .await?,
                                "get",
                                Args::new([text("default_workdir")]),
                            )
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&board_default).await? {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("task ");
shown_5 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
shown_5.push_str(" has workspace_kind=worktree but no workspace_path, and board ");
shown_5 += &shown(world, &board_slug, 'r', "").await?;
shown_5.push_str(" has no default_workdir set. Set a board default workdir (a git repo) or create the task with --workspace worktree:<absolute-repo-path>.");
Val::from(shown_5) }])).await?).await);
            }
            let anchor = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:Path",
                        Args::new([board_default.clone()]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(&world.call(&anchor, "is_absolute", Args::default()).await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("board ");
                            shown_6 += &shown(world, &board_slug, 'r', "").await?;
                            shown_6.push_str(" default_workdir ");
                            shown_6 += &shown(world, &board_default, 'r', "").await?;
                            shown_6
                                .push_str(" is not absolute; use an absolute path to a git repo");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            repo_root = call(
                world,
                "hermes_cli.kanban_db_workspace:_git_toplevel",
                Args::new([anchor.clone()]),
            )
            .await?;
            if repo_root.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("task ");
                            shown_7 +=
                                &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                            shown_7.push_str(" has workspace_kind=worktree but board ");
                            shown_7 += &shown(world, &board_slug, 'r', "").await?;
                            shown_7.push_str(" default_workdir ");
                            shown_7 += &shown(world, &board_default, 'r', "").await?;
                            shown_7.push_str(" is not inside a git repo");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "hermes_cli.kanban_db_workspace:_anchored_worktree",
                Args::new([
                    repo_root.clone(),
                    world.get(&task, "id").await?,
                    branch_name.clone(),
                ]),
            )
            .await;
        }
        let requested = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:Path",
                    Args::new([world.get(&task, "workspace_path").await?]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&requested, "is_absolute", Args::default())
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
                        let mut shown_8 = String::new();
                        shown_8.push_str("task ");
                        shown_8 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                        shown_8.push_str(" has non-absolute worktree path ");
                        shown_8 +=
                            &shown(world, &world.get(&task, "workspace_path").await?, 'r', "")
                                .await?;
                        shown_8.push_str("; use an absolute path");
                        Val::from(shown_8)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let requested_resolved = world
            .call(
                &requested,
                "resolve",
                Args::default().with("strict", Val::Bool(false)),
            )
            .await?;
        if world
            .is_true(&world.call(&requested, "exists", Args::default()).await?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:_is_linked_worktree_checkout",
                        Args::new([requested.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let actual_branch = call(
                world,
                "hermes_cli.kanban_db_workspace:_git_current_branch",
                Args::new([requested.clone()]),
            )
            .await?;
            if equal(world, &actual_branch, &branch_name).await? {
                return Ok(Val::tuple([
                    requested_resolved.clone(),
                    actual_branch.clone(),
                ]));
            }
            let fallback_root = call(
                world,
                "hermes_cli.kanban_db_workspace:_repo_root_for_worktree_target",
                Args::new([world.get(&requested, "parent").await?]),
            )
            .await?;
            if !fallback_root.is_none() {
                let fallback = op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &fallback_root, &text(".worktrees")).await?,
                    &world.get(&task, "id").await?,
                )
                .await?;
                if !equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:_path_key",
                        Args::new([world
                            .call(
                                &fallback,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
                            )
                            .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:_path_key",
                        Args::new([requested_resolved.clone()]),
                    )
                    .await?,
                )
                .await?
                {
                    call(
                        world,
                        "hermes_cli.kanban_db_workspace:_ensure_git_worktree",
                        Args::new([fallback_root.clone(), fallback.clone(), branch_name.clone()]),
                    )
                    .await?;
                    return Ok(Val::tuple([
                        world
                            .call(
                                &fallback,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
                            )
                            .await?,
                        branch_name.clone(),
                    ]));
                }
            }
            return Ok(Val::tuple([requested_resolved.clone(), {
                let first_9 = actual_branch.clone();
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    branch_name.clone()
                }
            }]));
        }
        repo_root = call(
            world,
            "hermes_cli.kanban_db_workspace:_git_toplevel",
            Args::new([requested.clone()]),
        )
        .await?;
        if !repo_root.is_none()
            && (equal(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_path_key",
                    Args::new([requested_resolved.clone()]),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_path_key",
                    Args::new([repo_root.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.kanban_db_workspace:_anchored_worktree",
                Args::new([
                    repo_root.clone(),
                    world.get(&task, "id").await?,
                    branch_name.clone(),
                ]),
            )
            .await;
        }
        repo_root = call(
            world,
            "hermes_cli.kanban_db_workspace:_repo_root_for_worktree_target",
            Args::new([world.get(&requested, "parent").await?]),
        )
        .await?;
        if repo_root.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("task ");
                        shown_10 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                        shown_10.push_str(" worktree path ");
                        shown_10 +=
                            &shown(world, &world.get(&task, "workspace_path").await?, 'r', "")
                                .await?;
                        shown_10.push_str(
                            " is not inside a git repo and does not point at a git repo root",
                        );
                        Val::from(shown_10)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.kanban_db_workspace:_ensure_git_worktree",
            Args::new([repo_root.clone(), requested.clone(), branch_name.clone()]),
        )
        .await?;
        Ok(Val::tuple([requested.clone(), branch_name.clone()]))
    })
}

/// `hermes_cli.kanban_db_workspace:resolve_workspace`
fn resolve_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let board = locals.take("board");
        let kind = {
            let first_1 = world.get(&task, "workspace_kind").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("scratch")
            }
        };
        if equal(world, &kind, &text("worktree")).await? {
            return item(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_workspace:_resolve_worktree_workspace",
                    Args::new([task.clone()]).with("board", board.clone()),
                )
                .await?,
                &Val::Int(0),
            )
            .await;
        }
        let mut p = Val::None;
        if (equal(world, &kind, &text("scratch")).await?)
            && !(world
                .is_true(&world.get(&task, "workspace_path").await?)
                .await?)
        {
            p = op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                        "workspaces_root",
                        Args::default().with("board", board.clone()),
                    )
                    .await?,
                &world.get(&task, "id").await?,
            )
            .await?;
        } else if equal(world, &kind, &text("scratch")).await? {
            p = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:Path",
                        Args::new([world.get(&task, "workspace_path").await?]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(&world.call(&p, "is_absolute", Args::default()).await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("task ");
                            shown_2 +=
                                &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                            shown_2.push_str(" has non-absolute workspace_path ");
                            shown_2 +=
                                &shown(world, &world.get(&task, "workspace_path").await?, 'r', "")
                                    .await?;
                            shown_2.push_str("; workspace paths must be absolute");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        } else if equal(world, &kind, &text("dir")).await? {
            if !(world
                .is_true(&world.get(&task, "workspace_path").await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("task ");
                            shown_3 +=
                                &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                            shown_3.push_str(" has workspace_kind=dir but no workspace_path");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            p = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db_workspace:Path",
                        Args::new([world.get(&task, "workspace_path").await?]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(&world.call(&p, "is_absolute", Args::default()).await?)
                .await?)
            {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("task ");
shown_4 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
shown_4.push_str(" has non-absolute workspace_path ");
shown_4 += &shown(world, &world.get(&task, "workspace_path").await?, 'r', "").await?;
shown_4.push_str("; use an absolute path (relative paths are ambiguous against the dispatcher's CWD)");
Val::from(shown_4) }])).await?).await);
            }
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("unknown workspace_kind: ");
                        shown_5 += &shown(world, &kind, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &p,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        Ok(p.clone())
    })
}

/// `hermes_cli.kanban_db_workspace:_set_task_column`
fn set_task_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let column = locals.take("column");
        let value = locals.take("value");
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_workspace:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("UPDATE tasks SET ");
                            shown_3 += &shown(world, &column, ' ', "").await?;
                            shown_3.push_str(" = ? WHERE id = ?");
                            Val::from(shown_3)
                        },
                        Val::tuple([value.clone(), task_id.clone()]),
                    ]),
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

/// `hermes_cli.kanban_db_workspace:set_workspace_path`
fn set_workspace_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let path = locals.take("path");
        call(
            world,
            "hermes_cli.kanban_db_workspace:_set_task_column",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("workspace_path"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_workspace:set_branch_name`
fn set_branch_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let branch_name = locals.take("branch_name");
        call(
            world,
            "hermes_cli.kanban_db_workspace:_set_task_column",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("branch_name"),
                call(world, "builtins:str", Args::new([branch_name.clone()])).await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_db_workspace:_path_key", path_key),
    code!("hermes_cli.kanban_db_workspace:_git", git),
    code!(
        "hermes_cli.kanban_db_workspace:_has_active_children",
        has_active_children
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_is_terminal_task",
        is_terminal_task
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_conn_uses_path",
        conn_uses_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_sibling_board_db_files",
        sibling_board_db_files
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_other_board_uses_path",
        other_board_uses_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_workspace_in_use_by_other",
        workspace_in_use_by_other
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_defer_shared_workspace_cleanup",
        defer_shared_workspace_cleanup
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_defer_shared_worktree_cleanup",
        defer_shared_worktree_cleanup
    ),
    code!("hermes_cli.kanban_db_workspace:_lexical_path", lexical_path),
    code!(
        "hermes_cli.kanban_db_workspace:_managed_scratch_path_info",
        managed_scratch_path_info
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_scratch_workspace",
        scratch_workspace
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_is_managed_scratch_path",
        is_managed_scratch_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_cleanup_workspace",
        cleanup_workspace
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_cleanup_worktree_workspace",
        cleanup_worktree_workspace
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_try_cleanup_parent_workspaces",
        try_cleanup_parent_workspaces
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_cleanup_worker_tmux",
        cleanup_worker_tmux
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_scratch_tip_sentinel_path",
        scratch_tip_sentinel_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_scratch_tip_shown",
        scratch_tip_shown
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_mark_scratch_tip_shown",
        mark_scratch_tip_shown
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_maybe_emit_scratch_tip",
        maybe_emit_scratch_tip
    ),
    code!("hermes_cli.kanban_db_workspace:_git_toplevel", git_toplevel),
    code!(
        "hermes_cli.kanban_db_workspace:_git_branch_exists",
        git_branch_exists
    ),
    code!("hermes_cli.kanban_db_workspace:_git_abs_path", git_abs_path),
    code!(
        "hermes_cli.kanban_db_workspace:_git_common_dir",
        git_common_dir
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_git_current_branch",
        git_current_branch
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_is_linked_worktree_checkout",
        is_linked_worktree_checkout
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_nearest_existing_path",
        nearest_existing_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_repo_root_for_worktree_target",
        repo_root_for_worktree_target
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_ensure_git_worktree",
        ensure_git_worktree
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_anchored_worktree",
        anchored_worktree
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_resolve_worktree_workspace",
        resolve_worktree_workspace
    ),
    code!(
        "hermes_cli.kanban_db_workspace:resolve_workspace",
        resolve_workspace
    ),
    code!(
        "hermes_cli.kanban_db_workspace:_set_task_column",
        set_task_column
    ),
    code!(
        "hermes_cli.kanban_db_workspace:set_workspace_path",
        set_workspace_path
    ),
    code!(
        "hermes_cli.kanban_db_workspace:set_branch_name",
        set_branch_name
    ),
];
